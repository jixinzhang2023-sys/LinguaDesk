use super::*;
use serde_json::json;

#[tokio::test]
async fn time_limit_cancels_a_connection_without_waiting_for_audio() {
    let (_control, stop) = watch::channel(String::new());
    let (_mute, mute) = watch::channel(0);
    let (_tx, rx) = mpsc::channel(10);
    let mut reached = 0;
    tokio::time::timeout(
        Duration::from_secs(1),
        run_with(
            rx,
            stop,
            mute,
            |event| {
                if matches!(event, Event::TimeLimit) {
                    reached += 1;
                }
            },
            || tokio::spawn(std::future::pending::<Result<Socket>>()),
            ROTATE_AFTER,
            Some(Instant::now() + Duration::from_millis(35)),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(reached, 1);
}

#[test]
fn usage_is_cumulative_and_retry_is_bounded() {
    let events: Vec<Value> = serde_json::from_str(include_str!(
        "../../tests/fixtures/qwen38-live-1796392761659.json"
    ))
    .unwrap();
    let usage = events.iter().find_map(Usage::read).unwrap();
    assert_eq!(usage.total_tokens, 91);
    assert_eq!(retry_delay(0), Some(Duration::from_secs(1)));
    assert_eq!(retry_delay(2), Some(Duration::from_secs(4)));
    assert_eq!(retry_delay(3), None);
}

#[tokio::test]
async fn reconnect_exhaustion_and_stop_cancel_pending_work() {
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    let attempts = Arc::new(AtomicUsize::new(0));
    let (control, stop) = watch::channel(String::new());
    let (_mute, mute) = watch::channel(0);
    let (tx, rx) = mpsc::channel(10);
    let producer = tokio::spawn(async move {
        let mut sequence = 0;
        loop {
            sequence += 1;
            if tx
                .send(Ok(Chunk {
                    pcm: vec![],
                    level: 0.,
                    sequence,
                    timestamp_ms: sequence * 100,
                    mute_epoch: 0,
                }))
                .await
                .is_err()
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    });
    let counted = attempts.clone();
    let result = run_with(
        rx,
        stop,
        mute,
        |_| {},
        move || {
            counted.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(async { Err(qwen::network("connection interrupted")) })
        },
        ROTATE_AFTER,
        None,
    )
    .await;
    assert!(matches!(result, Err(AppError::Network(_))));
    assert_eq!(attempts.load(Ordering::SeqCst), 4);
    producer.await.unwrap();
    drop(control);

    let (control, stop) = watch::channel(String::new());
    let (_mute, mute) = watch::channel(0);
    let (_tx, rx) = mpsc::channel(10);
    let (drop_tx, mut dropped) = mpsc::channel(1);
    struct PendingGuard(mpsc::Sender<()>);
    impl Drop for PendingGuard {
        fn drop(&mut self) {
            let _ = self.0.try_send(());
        }
    }
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(50)).await;
        control.send_replace("pause".into());
    });
    tokio::time::timeout(
        Duration::from_secs(1),
        run_with(
            rx,
            stop,
            mute,
            |_| {},
            move || {
                let guard = PendingGuard(drop_tx.clone());
                tokio::spawn(async move {
                    let _guard = guard;
                    std::future::pending::<Result<Socket>>().await
                })
            },
            ROTATE_AFTER,
            None,
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(1), dropped.recv())
            .await
            .unwrap(),
        Some(())
    );
}

#[tokio::test]
async fn rotation_drains_old_connection_and_usage_is_not_double_counted() {
    use futures_util::{SinkExt, StreamExt};
    use std::sync::Arc;
    use tokio::{
        net::{TcpListener, TcpStream},
        sync::Mutex,
    };
    use tokio_tungstenite::{tungstenite::protocol::Role, MaybeTlsStream, WebSocketStream};
    let (control, stop) = watch::channel(String::new());
    let (_mute, mute) = watch::channel(0);
    let (_tx, rx) = mpsc::channel(10);
    let servers = Arc::new(Mutex::new(Vec::new()));
    let tasks = servers.clone();
    let mut generations = 0;
    let mut maximum_usage = 0;
    run_with(rx, stop, mute, |event| {
        match event {
            Event::Connected(n) => generations = n,
            Event::Usage(usage) => {
                maximum_usage = maximum_usage.max(usage.total_tokens);
                if generations == 2 && usage.total_tokens == 182 { control.send_replace("stop".into()); }
            },
            _ => {}
        }
    }, move || {
        let tasks = tasks.clone();
        tokio::spawn(async move {
            let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
            let (client, server) = tokio::join!(TcpStream::connect(listener.local_addr().unwrap()), listener.accept());
            let socket = Socket::from_raw_socket(MaybeTlsStream::Plain(client.unwrap()), Role::Client, None).await;
            let mut server = WebSocketStream::from_raw_socket(server.unwrap().0, Role::Server, None).await;
            let task = tokio::spawn(async move {
                let event = json!({"type":"response.done","response":{"usage":{"input_tokens":75,"output_tokens":16,"total_tokens":91}}});
                for _ in 0..2 { server.send(Message::Text(event.to_string().into())).await.unwrap(); }
                while let Some(Ok(Message::Text(text))) = server.next().await {
                    if text.contains("session.finish") {
                        server.send(Message::Text(json!({"type":"session.finished"}).to_string().into())).await.unwrap();
                        break;
                    }
                }
            });
            tasks.lock().await.push(task);
            Ok(socket)
        })
    }, Duration::from_millis(50), None).await.unwrap();
    assert_eq!(generations, 2);
    assert_eq!(maximum_usage, 182);
    for task in servers.lock().await.drain(..) {
        task.await.unwrap();
    }
}

#[tokio::test]
#[ignore = "60-minute real cloud translation of the public sample; reads the saved credential"]
async fn cloud_soak_60_minutes() -> Result<()> {
    use windows_sys::Win32::System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        Threading::GetCurrentProcess,
    };
    let host = std::env::var("LINGUADESK_PROBE_HOST").map_err(|_| qwen::fail("需要控制台 Host"))?;
    let config = Config {
        host,
        region: "cn-beijing".into(),
        ..Config::default()
    };
    let duration = Duration::from_secs(3600);
    let started = Instant::now();
    let (control, stop) = watch::channel(String::new());
    let (_mute, mute) = watch::channel(0);
    let (tx, rx) = mpsc::channel(10);
    let producer = tokio::spawn(async move {
        let sample = include_bytes!("../../tests/integration/soak-sample.pcm");
        let mut timer = tokio::time::interval(Duration::from_millis(100));
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut sequence = 0;
        while started.elapsed() < duration {
            timer.tick().await;
            let block = sequence % (sample.len().div_ceil(3200) as u64 + 20);
            let begin = block as usize * 3200;
            let pcm = if begin < sample.len() {
                sample[begin..(begin + 3200).min(sample.len())].to_vec()
            } else {
                vec![0; 3200]
            };
            sequence += 1;
            if tx
                .try_send(Ok(Chunk {
                    pcm,
                    level: 0.1,
                    sequence,
                    timestamp_ms: started.elapsed().as_millis() as u64,
                    mute_epoch: 0,
                }))
                .is_err()
            {
                control.send_replace("stop".into());
                return Err(qwen::fail("长稳测试音频队列溢出或提前关闭"));
            }
        }
        control.send_replace("stop".into());
        Ok(())
    });
    let (mut generations, mut finals, mut usage) = (0, 0, None);
    let mut measurements = Vec::new();
    let mut minute = 0;
    let mut transcript = crate::subtitles::Transcript::default();
    let mut empty_finals = 0;
    let mut per_connection = BTreeMap::<u64, usize>::new();
    let mut last_final = Instant::now();
    let result = run(config, BTreeMap::new(), rx, stop, mute, None, |event| {
        if let Event::Server(_, value) = &event {
            transcript.apply(value);
        }
        match event {
            Event::Connected(value) => {
                generations = value;
                per_connection.insert(value, 0);
            }
            Event::Server(generation, event) if event["type"] == "response.text.done" => {
                if event["text"].as_str().is_some_and(|text| !text.trim().is_empty()) {
                    finals += 1;
                    *per_connection.entry(generation).or_default() += 1;
                    last_final = Instant::now();
                } else {
                    empty_finals += 1;
                }
            }
            Event::Usage(value) => usage = Some(value),
            _ => {}
        }
        let elapsed_minute = started.elapsed().as_secs() / 60;
        if elapsed_minute > minute {
            minute = elapsed_minute;
            let mut memory = PROCESS_MEMORY_COUNTERS::default();
            let bytes = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut memory, bytes) };
            measurements.push(json!({"minute":minute,"working_set":if ok != 0 {memory.WorkingSetSize} else {0},
                "connections":generations,"finals":finals,"seconds_since_final":last_final.elapsed().as_secs()}));
            assert!(transcript.rows().len() <= 50);
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/phase4-soak.json");
            std::fs::write(path, serde_json::to_vec_pretty(&json!({
                "elapsed_seconds": started.elapsed().as_secs(), "connections": generations,
                "final_translations": finals, "empty_final_events": empty_finals, "usage": usage,
                "samples": measurements, "completed": false
            })).unwrap()).unwrap();
            println!("minute={minute} connections={generations} final_translations={finals} working_set={}", memory.WorkingSetSize);
        }
    }).await;
    let producer_result = producer.await.map_err(|_| AppError::State)?;
    let report = json!({"elapsed_seconds":started.elapsed().as_secs(), "connections":generations,
        "final_translations":finals,"translations_per_connection":per_connection,
        "empty_final_events":empty_finals,"usage":usage,"samples":measurements,"completed":result.is_ok() && producer_result.is_ok()});
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/phase4-soak.json");
    std::fs::write(path, serde_json::to_vec_pretty(&report).unwrap())
        .map_err(|_| AppError::Storage)?;
    result?;
    producer_result?;
    assert!(started.elapsed() >= duration);
    assert!(
        generations >= 3,
        "must exercise production connection rotation"
    );
    assert!(
        per_connection.values().all(|count| *count > 0),
        "every rotated connection must return actual translations"
    );
    assert!(
        finals >= 60,
        "expected ongoing translation throughout the hour"
    );
    assert!(last_final.elapsed() < Duration::from_secs(60));
    Ok(())
}
