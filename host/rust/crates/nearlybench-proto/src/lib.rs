// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

pub mod v1 {
    include!(concat!(env!("OUT_DIR"), "/nearlybench.v1.rs"));
}

pub mod sim_v1 {
    include!(concat!(env!("OUT_DIR"), "/nearlybench.sim.v1.rs"));
}

pub mod pw_rpc_internal {
    include!(concat!(env!("OUT_DIR"), "/pw.rpc.internal.rs"));
}

pub mod hdlc;
pub mod rpc_hash;

pub use hdlc::{HdlcDecoder, HdlcFrame, DEFAULT_RPC_ADDRESS};
pub use rpc_hash::pw_rpc_hash;
