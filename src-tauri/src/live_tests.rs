use super::*;
use std::cell::Cell;

#[test]
fn limits_follow_every_entry_and_preserve_usage_through_pause() {
    let db = previously_authorized_microphone();
    let limits = Limits {
        max_minutes: 1,
        max_tokens: 100,
    };
    db.set("session_limits", &limits).unwrap();
    for action in START_ACTIONS {
        let mut session = Session::default();
        let request = session
            .prepare_start(&db, session.resolve(action), None, || Ok(()))
            .unwrap();
        let (stop, _) = session.begin(&request);
        assert_eq!(
            session.deadline(),
            session.started.map(|start| start + Duration::from_secs(60))
        );

        let before_pause = Usage {
            input_tokens: 70,
            output_tokens: 10,
            total_tokens: 80,
        };
        session.observe_usage(&Usage::default(), &before_pause);
        let warning = session.display.budget_notice.clone();
        assert!(warning.contains("80%"));
        assert!(stop.borrow().is_empty());
        session.started = Some(Instant::now() - Duration::from_secs(25));
        session.finish("pause", Ok(()));
        assert_eq!(session.display.seconds, 25);
        assert!(session
            .prepare_start(&db, "monitor", None, || Ok(()))
            .is_err());

        let request = session
            .prepare_start(&db, "start", None, || Ok(()))
            .unwrap();
        let (stop, _) = session.begin(&request);
        assert_eq!(
            session.deadline(),
            session
                .started
                .map(|start| start + Duration::from_secs(60) - session.elapsed)
        );
        assert_eq!(session.display.budget_notice, warning);
        assert_eq!(session.display.usage.as_ref().unwrap().total_tokens, 80);
        let after_resume = Usage {
            input_tokens: 10,
            output_tokens: 5,
            total_tokens: 15,
        };
        session.observe_usage(&before_pause, &after_resume);
        session.observe_usage(&before_pause, &after_resume);
        assert_eq!(session.display.usage.as_ref().unwrap().total_tokens, 95);
        assert!(stop.borrow().is_empty());

        // A final usage report during pause can end the whole session.
        session
            .control
            .as_ref()
            .unwrap()
            .send_replace("pause".into());
        session.observe_usage(
            &before_pause,
            &Usage {
                input_tokens: 16,
                total_tokens: 21,
                ..after_resume
            },
        );
        assert!(session.display.budget_notice.contains("Token 上限"));
        session.finish(&stop.borrow(), Ok(()));
        assert_eq!(session.display.phase, "idle");

        let request = session
            .prepare_start(&db, "start", None, || Ok(()))
            .unwrap();
        let (stop, _) = session.begin(&request);
        assert!(session.display.usage.is_none());
        assert!(session.display.budget_notice.is_empty());
        assert_eq!(session.elapsed, Duration::ZERO);
        session.observe_usage(
            &Usage::default(),
            &Usage {
                input_tokens: 90,
                output_tokens: 10,
                total_tokens: 100,
            },
        );
        assert_eq!(stop.borrow().as_str(), "stop");
        assert!(session.display.budget_notice.contains("Token 上限"));
    }
}

const HOST: &str = "ws-test.cn-beijing.maas.aliyuncs.com";

fn previously_authorized_microphone() -> Database {
    let db = Database::phase3_test_db();
    db.set(
        "audio_options",
        &Options {
            source: audio::Source::Microphone,
            device: "old-mic".into(),
            ..Options::default()
        },
    )
    .unwrap();
    db.set(
        "qwen_config",
        &Config {
            host: HOST.into(),
            region: "cn-beijing".into(),
            ..Config::default()
        },
    )
    .unwrap();
    db.set(&format!("consent_v4_microphone_{HOST}"), &true)
        .unwrap();
    db
}

fn system_sound() -> Options {
    Options {
        device: "speakers".into(),
        ..Options::default()
    }
}

const START_ACTIONS: [&str; 3] = ["start", "start", "toggle"]; // Page, tray, Alt+S.

#[tokio::test]
async fn all_start_entries_use_the_confirmed_system_device() {
    let db = previously_authorized_microphone();
    let session = Session::default();
    set_audio_editing(&db, true).unwrap();
    for action in START_ACTIONS {
        assert!(session
            .prepare_start(&db, session.resolve(action), None, || Ok(()))
            .is_err());
    }
    save_audio_settings(&db, system_sound()).unwrap();
    assert!(session
        .prepare_start(&db, "start", None, || Ok(()))
        .is_err());
    let consent = Consent {
        application: None,
        source: audio::Source::System,
        host: HOST.into(),
    };
    let stale_consent = Consent {
        application: None,
        source: audio::Source::Microphone,
        host: HOST.into(),
    };
    assert!(session
        .prepare_start(&db, "start", Some(&stale_consent), || Ok(()))
        .is_err());
    for (i, action) in START_ACTIONS.into_iter().enumerate() {
        let request = session
            .prepare_start(
                &db,
                session.resolve(action),
                (i == 0).then_some(&consent),
                || Ok(()),
            )
            .unwrap();
        let (_control, stop) = watch::channel(String::new());
        let (_mute, muted) = watch::channel(0);
        let connected = Cell::new(false);
        let connection = &connected;
        run_input(
            request,
            stop,
            muted,
            |options, _, _, output| {
                assert!(options.source == audio::Source::System);
                assert_eq!(options.device, "speakers");
                tokio::spawn(async move {
                    output.send(Ok(sample())).await.unwrap();
                })
            },
            |cloud, mut input, _, _| async move {
                assert_eq!(cloud.config.host, HOST);
                assert_eq!(input.recv().await.unwrap().unwrap().pcm, sample().pcm);
                connection.set(true);
                Ok(())
            },
            |_| panic!("cloud request entered local monitor"),
        )
        .await
        .unwrap();
        assert!(connected.get());
    }
    assert!(session
        .prepare_start(&db, "start", Some(&stale_consent), || Ok(()))
        .is_err());
}

fn sample() -> audio::Chunk {
    audio::Chunk {
        mute_epoch: 0,
        pcm: vec![0, 1],
        level: 0.25,
        sequence: 1,
        timestamp_ms: 100,
    }
}

#[test]
fn failed_save_keeps_every_start_entry_blocked() {
    let db = previously_authorized_microphone();
    let session = Session::default();
    set_audio_editing(&db, true).unwrap();
    db.fail_audio_settings_write();
    assert!(matches!(
        save_audio_settings(&db, system_sound()),
        Err(AppError::Storage)
    ));
    assert!(AudioSettings::read(&db).unwrap().options.source == audio::Source::Microphone);
    for action in START_ACTIONS {
        assert!(session
            .prepare_start(&db, session.resolve(action), None, || panic!(
                "blocked start checked credentials"
            ))
            .is_err());
    }
}

#[tokio::test]
async fn sleep_and_wake_stop_local_monitor_without_cloud_or_resume() {
    let db = previously_authorized_microphone();
    let mut session = Session::default();
    let request = session
        .prepare_start(&db, "monitor", None, || {
            panic!("local monitor checked credentials")
        })
        .unwrap();
    let (stop, mute) = session.begin(&request);
    let level_received = Cell::new(false);
    let control = session.control.clone().unwrap();
    let fake_audio = |_: Options,
                      mut stop: watch::Receiver<String>,
                      _,
                      output: mpsc::Sender<Result<audio::Chunk>>| {
        tokio::spawn(async move {
            output.send(Ok(sample())).await.unwrap();
            let _ = stop.changed().await;
        })
    };
    tokio::time::timeout(
        std::time::Duration::from_secs(2),
        run_input(
            request,
            stop.clone(),
            mute,
            fake_audio,
            |_, _, _, _| async { panic!("local monitor connected to the cloud") },
            |chunk| {
                assert_eq!(chunk.level, 0.25);
                level_received.set(true);
                session.suspend(); // Sleep.
                session.suspend(); // Wake while capture is winding down.
            },
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(level_received.get());
    assert_eq!(control.borrow().as_str(), "stop");
    session.finish(&stop.borrow(), Ok(()));
    session.suspend(); // A wake event after capture has already ended.
    assert_eq!(session.display.phase, "idle");
    assert_eq!(session.resolve("pause_resume"), "");

    let request = session
        .prepare_start(&db, "start", None, || Ok(()))
        .unwrap();
    let (stop, _) = session.begin(&request);
    session.suspend();
    session.finish(&stop.borrow(), Ok(()));
    assert_eq!(session.display.phase, "paused");
    let action = session.resolve("pause_resume");
    assert_eq!(action, "start");
    assert!(session
        .prepare_start(&db, action, None, || Ok(()))
        .unwrap()
        .cloud
        .is_some());
}
