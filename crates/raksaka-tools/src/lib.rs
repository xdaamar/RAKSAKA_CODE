//! Execution tools, deterministic safety gate, atomic file patcher, and code reader.

pub mod code_reader;
pub mod dep_audit;
pub mod fs_atomic;
pub mod live_docs;
pub mod mem_graph;
pub mod perf_check;
pub mod safety_gate;
pub mod search;
pub mod sec_scanner;
pub mod shell_exec;
pub mod test_runner;
pub mod web_tier1;
