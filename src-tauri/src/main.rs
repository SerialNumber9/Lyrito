#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--mcp-guard") {
        lyrito_lib::mcp::run();
        return;
    }
    lyrito_lib::run();
}
