use crate::{
    core::error::{AppError, Result},
    qwen::fail,
};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, watch};
use wasapi::*;
mod application;
use application::Target;

struct Apartment;
impl Apartment {
    fn enter() -> Result<Self> {
        initialize_mta()
            .ok()
            .map_err(|_| fail("Windows 音频初始化失败"))?;
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        // All WASAPI interfaces are dropped first on this thread.
        unsafe { deinitialize() }
    }
}
fn device_error(e: WasapiError) -> AppError {
    match e {
        WasapiError::Windows(ref err) if err.code().0 as u32 == 0x8889000a => {
            fail("播放设备正被其他程序独占，请关闭独占模式")
        }
        WasapiError::Windows(ref err) if err.code().0 as u32 == 0x88890008 => {
            fail("播放设备不支持当前音频格式")
        }
        _ => AppError::DeviceUnavailable,
    }
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Endpoint {
    pub id: String,
    name: String,
}
#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    #[default]
    System,
    Application,
    Microphone,
}
impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Application => "application",
            Self::Microphone => "microphone",
        }
    }
    fn direction(self) -> Direction {
        match self {
            Self::System | Self::Application => Direction::Render,
            Self::Microphone => Direction::Capture,
        }
    }
    fn error(self, error: WasapiError) -> AppError {
        if self == Self::Application {
            return fail("无法采集指定应用的声音，请确认应用仍在运行并重新选择");
        }
        if self == Self::System {
            return device_error(error);
        }
        match error {
            WasapiError::Windows(ref err) if err.code().0 as u32 == 0x80070005 => {
                fail("麦克风访问被拒绝，请检查 Windows 麦克风权限")
            }
            WasapiError::Windows(ref err) if err.code().0 as u32 == 0x8889000a => {
                fail("麦克风被其他程序独占")
            }
            _ => AppError::DeviceUnavailable,
        }
    }
}
pub fn endpoints(source: Source) -> Result<Vec<Endpoint>> {
    let _apt = Apartment::enter()?;
    if source == Source::Application {
        return application::endpoints();
    }
    let device_error = |e| source.error(e);
    let list = DeviceEnumerator::new()
        .map_err(device_error)?
        .get_device_collection(source.direction())
        .map_err(device_error)?;
    (0..list.get_nbr_devices().map_err(device_error)?)
        .map(|i| {
            let d = list.get_device_at_index(i).map_err(device_error)?;
            Ok(Endpoint {
                id: d.get_id().map_err(device_error)?,
                name: d.get_friendlyname().map_err(device_error)?,
            })
        })
        .collect()
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    #[serde(default)]
    pub source: Source,
    pub device: String,
    pub threshold: f32,
    pub gate: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            source: Source::System,
            device: String::new(),
            threshold: 0.008,
            gate: true,
        }
    }
}
impl Options {
    pub fn application(&self) -> Result<Option<Endpoint>> {
        if self.source == Source::Application {
            return Ok(Some(Target::resolve(&self.device)?.endpoint));
        }
        Ok(None)
    }

    pub fn validate(&self) -> Result<()> {
        if !(0.001..=0.1).contains(&self.threshold) {
            return Err(fail("静音门限超出范围"));
        }
        self.application()?;
        Ok(())
    }
}
pub struct Chunk {
    pub mute_epoch: u64,
    pub pcm: Vec<u8>,
    pub level: f32,
    pub sequence: u64,
    pub timestamp_ms: u64,
}
struct Converter {
    rate: u32,
    filled: u32,
    sum: f64,
}
impl Converter {
    // Integrate each mono input frame over a 16 kHz output interval. Carry fractional
    // coverage across WASAPI packets so 44.1 kHz clocks do not drift.
    fn push(&mut self, sample: f32, out: &mut Vec<i16>) {
        let mut span = 16000;
        while span > 0 {
            let take = span.min(self.rate - self.filled);
            self.sum += sample as f64 * take as f64;
            self.filled += take;
            span -= take;
            if self.filled == self.rate {
                out.push(((self.sum / self.rate as f64).clamp(-1., 1.) * 32767.).round() as i16);
                self.sum = 0.;
                self.filled = 0;
            }
        }
    }
}
struct Gate {
    tail: u8,
}
fn encode_block(block: &[i16], gate: &mut Gate, opts: &Options) -> (f32, Vec<u8>) {
    let rms = (block
        .iter()
        .map(|v| (*v as f32 / 32768.).powi(2))
        .sum::<f32>()
        / block.len() as f32)
        .sqrt();
    let pcm = if gate.admit(rms, opts) {
        block.iter().flat_map(|v| v.to_le_bytes()).collect()
    } else {
        Vec::new()
    };
    (rms, pcm)
}
impl Gate {
    fn admit(&mut self, rms: f32, o: &Options) -> bool {
        if rms >= o.threshold {
            self.tail = 4;
            true
        } else if self.tail > 0 {
            self.tail -= 1;
            true
        } else {
            !o.gate && rms > 0.
        }
    }
}
pub fn capture(
    opts: Options,
    stop: watch::Receiver<String>,
    mute: watch::Receiver<u64>,
    tx: mpsc::Sender<Chunk>,
    on_open: impl FnOnce(Endpoint),
) -> Result<()> {
    let _apt = Apartment::enter()?;
    let device_error = |e| opts.source.error(e);
    let target = (opts.source == Source::Application)
        .then(|| Target::resolve(&opts.device))
        .transpose()?;
    let mut default_monitor = None;
    let (mut client, rate, channels, endpoint) = if let Some(target) = &target {
        // Process loopback has no endpoint mix format. Include only the chosen process tree.
        let client =
            AudioClient::new_application_loopback_client(target.pid, true).map_err(device_error)?;
        (client, 48_000, 2, target.endpoint.clone())
    } else {
        let enumerator = DeviceEnumerator::new().map_err(device_error)?;
        let device = if opts.device.is_empty() {
            let device = enumerator.get_default_device(opts.source.direction());
            default_monitor = Some(enumerator);
            device
        } else {
            enumerator.get_device(&opts.device)
        }
        .map_err(device_error)?;
        if device.get_direction() != opts.source.direction() {
            return Err(fail("所选设备与音频来源不匹配"));
        }
        let client = device.get_iaudioclient().map_err(device_error)?;
        let mix = client.get_mixformat().map_err(device_error)?;
        let id = device.get_id().map_err(device_error)?;
        let name = device.get_friendlyname().unwrap_or_else(|_| id.clone());
        (
            client,
            mix.get_samplespersec(),
            mix.get_nchannels(),
            Endpoint { id, name },
        )
    };
    if rate == 0 || channels == 0 {
        return Err(fail("设备格式无效"));
    }
    let format = WaveFormat::new(
        32,
        32,
        SampleType::Float,
        rate as usize,
        channels as usize,
        None,
    );
    client
        .initialize_client(
            &format,
            Direction::Capture,
            StreamMode::EventsShared {
                autoconvert: true,
                buffer_duration_hns: if target.is_some() { 0 } else { 200_000 },
            },
            None,
        )
        .map_err(device_error)?;
    let wake = client.set_get_eventhandle().map_err(device_error)?;
    let input = client.get_audiocaptureclient().map_err(device_error)?;
    let stride = 4 * channels as usize;
    // GetBufferSize can report bogus sizes for process loopback. Bound its packet to one second.
    let frames = if target.is_some() {
        rate
    } else {
        client.get_buffer_size().map_err(device_error)?
    };
    let mut buffer = vec![0; frames as usize * stride];
    let mut converter = Converter {
        rate,
        filled: 0,
        sum: 0.,
    };
    let mut samples = Vec::with_capacity(1600);
    let mut gate = Gate { tail: 0 };
    let start = Instant::now();
    let mut last_tick = start;
    let mut last_packet = start;
    let mut seq = 0;
    let device_id = endpoint.id.clone();
    let mut checked_device = Instant::now();
    let mut awake = std::time::SystemTime::now();
    let mut epoch = 0;
    let mut deliver = |epoch, level, pcm| -> Result<()> {
        seq += 1;
        tx.try_send(Chunk {
            mute_epoch: epoch,
            pcm,
            level,
            sequence: seq,
            timestamp_ms: start.elapsed().as_millis() as u64,
        })
        .map_err(|_| fail("音频队列已满或关闭，会话已停止"))
    };
    if !stop.borrow().is_empty() || tx.is_closed() {
        return Ok(());
    }
    client.start_stream().map_err(device_error)?;
    if let Some(target) = &target {
        target.check_running()?;
    }
    on_open(endpoint);
    while stop.borrow().is_empty() && !tx.is_closed() {
        let _ = wake.wait_for_event(40);
        if awake.elapsed().unwrap_or(Duration::MAX) > Duration::from_secs(8) {
            return Err(AppError::Suspended);
        }
        awake = std::time::SystemTime::now();
        if let Some(target) = &target {
            target.check_running()?;
        } else if let Some(enumerator) = default_monitor
            .as_ref()
            .filter(|_| checked_device.elapsed() >= Duration::from_secs(1))
        {
            let current = enumerator
                .get_default_device(opts.source.direction())
                .map_err(device_error)?;
            if current.get_id().map_err(device_error)? != device_id {
                return Err(AppError::DeviceChanged);
            }
            checked_device = Instant::now();
        }
        while stop.borrow().is_empty()
            && input
                .get_next_packet_size()
                .map_err(device_error)?
                .unwrap_or(0)
                > 0
        {
            let (n, info) = input.read_from_device(&mut buffer).map_err(device_error)?;
            if let Some(target) = &target {
                target.check_running()?;
            }
            last_packet = Instant::now();
            let current = *mute.borrow();
            if current != epoch {
                samples.clear();
                converter.filled = 0;
                converter.sum = 0.;
                gate.tail = 0;
                epoch = current;
                // Discard the packet across the transition along with the partial block.
                continue;
            }
            if epoch & 1 != 0 {
                continue;
            }
            let packet = &mut buffer[..n as usize * stride];
            if info.flags.silent {
                packet.fill(0);
            }
            for frame in packet.chunks_exact(stride) {
                let mono = frame
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|v| f32::from_le_bytes(*v))
                    .sum::<f32>()
                    / channels as f32;
                converter.push(mono, &mut samples);
                if samples.len() >= 1600 {
                    let (rms, pcm) = encode_block(&samples[..1600], &mut gate, &opts);
                    deliver(epoch, rms, pcm)?;
                    samples.drain(..1600);
                    last_tick = Instant::now();
                }
            }
        }
        if (*mute.borrow() != epoch || epoch & 1 != 0)
            && last_tick.elapsed() >= Duration::from_millis(100)
        {
            deliver(*mute.borrow(), 0., Vec::new())?;
            last_tick = Instant::now();
        } else if last_packet.elapsed() >= Duration::from_millis(100)
            && last_tick.elapsed() >= Duration::from_millis(100)
        {
            // Some render endpoints cease producing packets when playback ends.
            // Flush the final partial block and advance the same hangover as real silence.
            if samples.is_empty() && gate.tail == 0 {
                deliver(epoch, 0., Vec::new())?;
            } else {
                samples.resize(1600, 0);
                let (level, pcm) = encode_block(&samples, &mut gate, &opts);
                deliver(epoch, level, pcm)?;
                samples.clear();
            }
            converter.filled = 0;
            converter.sum = 0.;
            last_tick = Instant::now();
        }
    }
    client.stop_stream().map_err(device_error)
}

pub async fn supervise(
    opts: Options,
    stop: watch::Receiver<String>,
    mute: watch::Receiver<u64>,
    output: mpsc::Sender<Result<Chunk>>,
    on_device: impl Fn(Option<Endpoint>) + Clone + Send + 'static,
) {
    let mut failures = 0;
    let started = Instant::now();
    let mut sequence = 0;
    loop {
        if !stop.borrow().is_empty() || output.is_closed() {
            break;
        }
        let (tx, mut rx) = mpsc::channel(10);
        let (options, control, muted) = (opts.clone(), stop.clone(), mute.clone());
        let on_open = on_device.clone();
        let worker = tokio::task::spawn_blocking(move || {
            capture(options, control, muted, tx, |device| on_open(Some(device)))
        });
        while let Some(mut chunk) = rx.recv().await {
            sequence += 1;
            chunk.sequence = sequence;
            chunk.timestamp_ms = started.elapsed().as_millis() as u64;
            if output.try_send(Ok(chunk)).is_err() {
                break;
            }
        }
        drop(rx);
        let result = worker.await.unwrap_or(Err(AppError::State));
        on_device(None);
        match result {
            Err(AppError::DeviceChanged) => continue,
            Err(AppError::DeviceUnavailable) if failures < 3 => {
                failures += 1;
                let mut stop = stop.clone();
                tokio::select! {
                    _ = stop.changed() => break,
                    _ = tokio::time::sleep(Duration::from_millis(500)) => {}
                }
            }
            Err(error) if stop.borrow().is_empty() && !output.is_closed() => {
                let _ = output.send(Err(error)).await;
                break;
            }
            _ => break,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires an available Windows microphone; no audio is saved or uploaded"]
    async fn local_microphone_stays_muted() -> Result<()> {
        let devices = tokio::task::spawn_blocking(|| endpoints(Source::Microphone))
            .await
            .unwrap()?;
        if devices.is_empty() {
            return Err(fail("Windows 未枚举到可用麦克风"));
        }
        let (control, stop) = watch::channel(String::new());
        let (_mute, muted) = watch::channel(1);
        let (tx, mut rx) = mpsc::channel(10);
        let options = Options {
            source: Source::Microphone,
            ..Options::default()
        };
        let worker = tokio::task::spawn_blocking(move || capture(options, stop, muted, tx, |_| {}));
        let chunk = tokio::time::timeout(Duration::from_secs(3), rx.recv()).await;
        control.send_replace("stop".into());
        tokio::time::timeout(Duration::from_secs(2), worker)
            .await
            .unwrap()
            .unwrap()?;
        let chunk = chunk.unwrap().expect("expected a muted heartbeat");
        assert!((chunk.pcm.is_empty()) && chunk.level == 0. && chunk.mute_epoch == 1);
        Ok(())
    }

    #[tokio::test]
    #[ignore = "plays a short local test tone on the default Windows output"]
    async fn playback_tone_reaches_loopback() {
        use std::f32::consts::TAU;
        use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT};

        let (control, stop) = watch::channel(String::new());
        let (tx, mut rx) = mpsc::channel(10);
        let (_mute, muted) = watch::channel(0);
        let capture = tokio::task::spawn_blocking(move || {
            capture(Options::default(), stop, muted, tx, |_| {})
        });
        let detected = tokio::time::timeout(Duration::from_secs(8), async {
            rx.recv().await?;
            let playback = tokio::task::spawn_blocking(|| {
                let mut wave = b"RIFF".to_vec();
                wave.extend(32036u32.to_le_bytes());
                wave.extend(b"WAVEfmt ");
                wave.extend(16u32.to_le_bytes());
                wave.extend([1, 0, 1, 0]);
                wave.extend(16000u32.to_le_bytes());
                wave.extend(32000u32.to_le_bytes());
                wave.extend([2, 0, 16, 0]);
                wave.extend(b"data");
                wave.extend(32000u32.to_le_bytes());
                for i in 0..16000 {
                    let tone = (TAU * 640. * i as f32 / 16000.).sin();
                    wave.extend(((tone * 6000.) as i16).to_le_bytes());
                }
                // Synchronous memory playback keeps the RIFF buffer alive through the call.
                unsafe {
                    PlaySoundW(
                        wave.as_ptr().cast(),
                        std::ptr::null_mut(),
                        SND_MEMORY | SND_NODEFAULT,
                    ) != 0
                }
            });
            let mut matches = 0;
            while let Some(chunk) = rx.recv().await {
                if chunk.pcm.len() == 3200 {
                    let (mut x, mut y) = (0., 0.);
                    for (i, bytes) in chunk.pcm.as_chunks::<2>().0.iter().enumerate() {
                        let sample = i16::from_le_bytes(*bytes) as f32 / 32768.;
                        let (sin, cos) = (TAU * 640. * i as f32 / 16000.).sin_cos();
                        x += sample * cos;
                        y += sample * sin;
                    }
                    if x.hypot(y) / 1600. > chunk.level * 0.5 && chunk.level > 0.001 {
                        matches += 1;
                    }
                }
                if playback.is_finished() {
                    break;
                }
            }
            Some(playback.await.unwrap() && matches >= 3)
        })
        .await;
        control.send_replace("stop".into());
        tokio::time::timeout(Duration::from_secs(2), capture)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(
            detected.unwrap(),
            Some(true),
            "expected three 100 ms blocks containing the playback tone"
        );
    }
    #[tokio::test]
    #[ignore = "requires a Windows playback endpoint; local only"]
    async fn local_loopback_stops() -> Result<()> {
        let devices = tokio::task::spawn_blocking(|| endpoints(Source::System))
            .await
            .unwrap()?;
        assert!(!devices.is_empty());
        let (control, stop) = watch::channel(String::new());
        let (tx, mut rx) = mpsc::channel(10);
        let (_mute, muted) = watch::channel(0);
        let worker = tokio::task::spawn_blocking(move || {
            capture(Options::default(), stop, muted, tx, |_| {})
        });
        let chunk = tokio::time::timeout(Duration::from_secs(4), rx.recv()).await;
        control.send_replace("stop".into());
        tokio::time::timeout(Duration::from_secs(2), worker)
            .await
            .unwrap()
            .unwrap()?;
        assert!(chunk.unwrap().is_some());
        Ok(())
    }
    #[test]
    fn conversion_and_hangover() {
        for rate in [44100, 48000] {
            let mut c = Converter {
                rate,
                filled: 0,
                sum: 0.,
            };
            let mut out = vec![];
            for _ in 0..rate {
                c.push(0.5, &mut out);
            }
            assert_eq!(out.len(), 16000);
            assert!(out.iter().all(|n| *n == 16384));
        }
        let mut g = Gate { tail: 0 };
        let o = Options::default();
        assert!(!g.admit(0., &o));
        assert!(g.admit(0.2, &o));
        for _ in 0..4 {
            assert!(g.admit(0., &o));
        }
        assert!(!g.admit(0., &o));
    }
}
