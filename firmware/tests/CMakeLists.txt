# Copyright 2026 NearlyBench Contributors
# SPDX-License-Identifier: Apache-2.0

cmake_minimum_required(VERSION 3.20.0)

if(NOT DEFINED ENV{PW_ROOT})
  set(ENV{PW_ROOT} "${CMAKE_CURRENT_SOURCE_DIR}/../deps/pigweed")
endif()

set(dir_pw_third_party_nanopb "${CMAKE_CURRENT_SOURCE_DIR}/../modules/lib/nanopb" CACHE PATH "" FORCE)
set(pw_protobuf_compiler_PYTHON_OUT_DIR "${CMAKE_BINARY_DIR}/pw_python_protos" CACHE PATH "" FORCE)

find_package(Zephyr REQUIRED HINTS $ENV{ZEPHYR_BASE})
project(nearlybench_ztests LANGUAGES C CXX)

include($ENV{PW_ROOT}/pw_build/pigweed.cmake)
include($ENV{PW_ROOT}/pw_protobuf_compiler/proto.cmake)

set(NB_PROTO_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../../proto")
set(NB_APP_SRC "${CMAKE_CURRENT_SOURCE_DIR}/../app/src")

pw_proto_library(nearlybench_test_protos
  STRIP_PREFIX "${NB_PROTO_DIR}"
  SOURCES
    "${NB_PROTO_DIR}/lab_instrument.proto"
    "${NB_PROTO_DIR}/sim_bench.proto"
  INPUTS
    "${NB_PROTO_DIR}/lab_instrument.options"
    "${NB_PROTO_DIR}/sim_bench.options"
)

target_include_directories(app PRIVATE "${NB_APP_SRC}")

target_sources(app PRIVATE
  src/test_firmware.cpp
  "${NB_APP_SRC}/hal/nb_hal_sim.cpp"
  "${NB_APP_SRC}/hal/gpio_bist.cpp"
  "${NB_APP_SRC}/hal/scope_trigger.cpp"
  "${NB_APP_SRC}/bus_pirate/bp_cli.cpp"
  "${NB_APP_SRC}/storage/cal_storage.cpp"
  "${NB_APP_SRC}/hal/drivers/husb238_pd.cpp"
  "${NB_APP_SRC}/hal/drivers/ina219_mon.cpp"
  "${NB_APP_SRC}/hal/drivers/mcp4251_psu.cpp"
)

target_link_libraries(app PRIVATE
  nearlybench_test_protos.nanopb
)
