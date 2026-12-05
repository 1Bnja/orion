//! Lanzar programas desde una app de ventana: lo usa todo lo que corre git, curl o un CLI.

use std::process::Command;

#[cfg(windows)]
pub(crate) const CURL: &str = "curl.exe";
#[cfg(not(windows))]
pub(crate) const CURL: &str = "curl";
/// Un programa sin que aparezca una consola negra (en Windows; Orion es una app de ventana).
pub(crate) fn quiet(program: &str) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}
