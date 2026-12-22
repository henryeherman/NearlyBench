// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// HTTP JSON API for AI agents & browser clients.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use nearlybench_core::NearlyBenchClient;
use serde_json::{json, Value};

use crate::tools::{dispatch_tool, tool_definitions};

type AppState = Arc<NearlyBenchClient>;

fn err_json(e: anyhow::Error) -> (StatusCode, Json<Value>) {
    (
        StatusCode::BAD_GATEWAY,
        Json(json!({ "ok": false, "error": format!("{e:#}") })),
    )
}

async fn health() -> Json<Value> {
    Json(json!({ "ok": true, "service": "nearlybench-agent" }))
}

async fn list_tools() -> Json<Value> {
    Json(json!({ "tools": tool_definitions() }))
}

async fn call_tool(
    State(client): State<AppState>,
    Path(name): Path<String>,
    Json(args): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    dispatch_tool(&client, &name, &args)
        .await
        .map(Json)
        .map_err(err_json)
}

async fn get_info(State(client): State<AppState>) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    dispatch_tool(&client, "nb_get_device_info", &json!({}))
        .await
        .map(Json)
        .map_err(err_json)
}

async fn post_scope_capture(
    State(client): State<AppState>,
    Json(args): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    dispatch_tool(&client, "nb_capture_scope", &args)
        .await
        .map(Json)
        .map_err(err_json)
}

async fn post_awg(
    State(client): State<AppState>,
    Json(args): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    dispatch_tool(&client, "nb_configure_awg", &args)
        .await
        .map(Json)
        .map_err(err_json)
}

async fn post_psu(
    State(client): State<AppState>,
    Json(args): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    dispatch_tool(&client, "nb_set_power_rails", &args)
        .await
        .map(Json)
        .map_err(err_json)
}

async fn get_psu(State(client): State<AppState>) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    dispatch_tool(&client, "nb_get_power_telemetry", &json!({}))
        .await
        .map(Json)
        .map_err(err_json)
}

async fn post_dmm(
    State(client): State<AppState>,
    Json(args): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    dispatch_tool(&client, "nb_measure_dmm", &args)
        .await
        .map(Json)
        .map_err(err_json)
}

async fn post_bist(State(client): State<AppState>) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    dispatch_tool(&client, "nb_run_bist", &json!({}))
        .await
        .map(Json)
        .map_err(err_json)
}

async fn post_bp(
    State(client): State<AppState>,
    Json(args): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    dispatch_tool(&client, "nb_bus_pirate", &args)
        .await
        .map(Json)
        .map_err(err_json)
}

async fn post_sim_dut(
    State(client): State<AppState>,
    Json(args): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    dispatch_tool(&client, "nb_sim_configure_dut", &args)
        .await
        .map(Json)
        .map_err(err_json)
}

async fn post_sim_fault(
    State(client): State<AppState>,
    Json(args): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    dispatch_tool(&client, "nb_sim_inject_fault", &args)
        .await
        .map(Json)
        .map_err(err_json)
}

pub fn build_router(client: Arc<NearlyBenchClient>) -> Router {
    Router::new()
        .route("/api/v1/health", get(health))
        .route("/api/v1/tools", get(list_tools))
        .route("/api/v1/tools/{name}", post(call_tool))
        .route("/api/v1/info", get(get_info))
        .route("/api/v1/scope/capture", post(post_scope_capture))
        .route("/api/v1/awg", post(post_awg))
        .route("/api/v1/psu", post(post_psu).get(get_psu))
        .route("/api/v1/dmm", post(post_dmm))
        .route("/api/v1/bist", post(post_bist))
        .route("/api/v1/bp", post(post_bp))
        .route("/api/v1/sim/dut", post(post_sim_dut))
        .route("/api/v1/sim/fault", post(post_sim_fault))
        .with_state(client)
}
