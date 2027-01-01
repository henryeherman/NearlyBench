// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Live Pigweed RPC integration tests covering server-streaming RPCs,
// AWG arbitrary waveform upload, DIO config, and multi-client HDLC mux concurrency.
// Runs automatically when `NB_RPC_ADDR` is set (e.g. inside `make test-integration`).

use nearlybench_core::{v1, NearlyBenchClient};

fn rpc_addr() -> Option<String> {
    std::env::var("NB_RPC_ADDR").ok().filter(|s| !s.trim().is_empty())
}

#[tokio::test]
async fn live_streaming_rpcs_arbitrary_awg_and_dio() {
    let Some(addr) = rpc_addr() else {
        return; // Skipped when running offline `cargo test`
    };
    let client = NearlyBenchClient::connect(&addr)
        .await
        .expect("connect to live NearlyBench RPC");

    // 1. Server-streaming ScopeService.StreamSamples
    let frames = client
        .scope_stream(&v1::StreamRequest {
            channel_mask: 3,
            max_frames: 4,
            interval_ms: 20,
        })
        .await
        .expect("ScopeService.StreamSamples");
    assert_eq!(frames.len(), 4, "expected 4 streamed scope chunks");
    for f in &frames {
        assert!(!f.ch1_samples.is_empty());
        assert!(!f.ch2_samples.is_empty());
    }

    // 2. Server-streaming PowerSupplyService.StreamTelemetry
    let samples = client
        .psu_stream_telemetry(&v1::TelemetryStreamRequest {
            interval_ms: 20,
            max_samples: 3,
        })
        .await
        .expect("PowerSupplyService.StreamTelemetry");
    assert_eq!(samples.len(), 3, "expected 3 streamed PSU telemetry samples");
    for t in &samples {
        assert!(t.v_plus.is_some());
        assert!(t.usb_pd.is_some());
    }

    // 3. AwgService.UploadArbitrary
    let lut: Vec<i32> = (0..64)
        .map(|i| ((i as f32 / 64.0 * std::f32::consts::TAU).sin() * 1500.0) as i32)
        .collect();
    let arb = client
        .awg_upload_arbitrary(&v1::ArbitraryBuffer {
            channel: 0,
            offset: 0,
            total_length: 64,
            samples: lut,
        })
        .await
        .expect("AwgService.UploadArbitrary");
    assert!(arb.ok);

    // 4. BusPirateService.SetDioConfig
    let dio = client
        .dio_set_config(&v1::DioConfig {
            direction_mask: 0x0F,
            output_mask: 0x05,
            vref: v1::VrefLevel::Vref3v3 as i32,
        })
        .await
        .expect("BusPirateService.SetDioConfig");
    assert_eq!(dio.vref, v1::VrefLevel::Vref3v3 as i32);

    // 5. Internal Loopback mode toggle via ScopeService
    let st_lb = client
        .scope_configure(&v1::ScopeConfig {
            sample_rate_hz: 100_000,
            record_length: 256,
            internal_loopback: true,
            ..Default::default()
        })
        .await
        .expect("ScopeService.Configure loopback=true");
    assert!(st_lb.internal_loopback);
    let fr_lb = client
        .scope_capture(&v1::CaptureRequest {
            channel_mask: 3,
            num_samples: 256,
        })
        .await
        .expect("ScopeService.CaptureFrame loopback=true");
    assert!(fr_lb.internal_loopback);
    let st_ext = client
        .scope_configure(&v1::ScopeConfig {
            sample_rate_hz: 100_000,
            record_length: 256,
            internal_loopback: false,
            ..Default::default()
        })
        .await
        .expect("ScopeService.Configure loopback=false");
    assert!(!st_ext.internal_loopback);
}

#[tokio::test]
async fn live_multiclient_hdlc_mux_concurrency() {
    let Some(addr) = rpc_addr() else {
        return;
    };

    let mut handles = Vec::new();
    for worker in 0u32..4 {
        let target = addr.clone();
        handles.push(tokio::spawn(async move {
            let client = NearlyBenchClient::connect(&target)
                .await
                .expect("concurrent mux connect");
            for iter in 0u32..5 {
                let seq = worker * 100 + iter + 1;
                let resp = client.ping(seq).await.expect("concurrent ping");
                assert_eq!(resp.sequence, seq);
            }
        }));
    }

    for h in handles {
        h.await.expect("worker panicked");
    }
}
