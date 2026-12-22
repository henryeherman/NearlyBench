// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0
//
// AI-Agent-first API for NearlyBench:
//   - HTTP REST/JSON API (Axum) with self-describing `/api/v1/tools` manifest
//   - Model Context Protocol (MCP) JSON-RPC 2.0 stdio server

pub mod http_api;
pub mod mcp;
pub mod tools;
