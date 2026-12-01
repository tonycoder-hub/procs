use crate::process::ProcessInfo;
use crate::Column;
use std::cmp;
use std::collections::HashMap;

pub struct Tty {
    header: String,
    unit: String,
    fmt_contents: HashMap<i32, String>,
    raw_contents: HashMap<i32, String>,
    width: usize,
}

impl Tty {
    pub fn new(header: Option<String>) -> Self {
        let header = header.unwrap_or_else(|| String::from("TTY"));
        let unit = String::new();
        Self {
            fmt_contents: HashMap::new(),
            raw_contents: HashMap::new(),
            width: 0,
            header,
            unit,
        }
    }
}

macro_rules! tty_column {
    () => {
        crate::column_default_display_header!();
        crate::column_default_display_unit!();
        crate::column_default_display_content!();
        crate::column_default_display_json!();
        fn find_partial(&self, pid: i32, keyword: &str, content_to_lowercase: bool) -> bool {
            // Match the whole device name. A partial search would treat "pts/1"
            // as a hit for "pts/10".
            self.find_exact(pid, keyword, content_to_lowercase)
        }
        crate::column_default_find_exact!();
        crate::column_default_sorted_pid!(String);
        crate::column_default_apply_visible!();
        crate::column_default_reset_width!();
        crate::column_default_update_width!();
        crate::column_default_get_width!();
        crate::column_default_is_numeric!(false);
    };
}

#[cfg(any(target_os = "linux", target_os = "android"))]
impl Column for Tty {
    fn add(&mut self, proc: &ProcessInfo) {
        let (major, minor) = proc.curr_proc.stat().tty_nr();
        let fmt_content = if major == 136 {
            format!("pts/{minor}")
        } else {
            String::new()
        };
        let raw_content = fmt_content.clone();

        self.fmt_contents.insert(proc.pid, fmt_content);
        self.raw_contents.insert(proc.pid, raw_content);
    }

    tty_column!();
}

#[cfg(target_os = "macos")]
impl Column for Tty {
    fn add(&mut self, proc: &ProcessInfo) {
        let dev = proc.curr_task.pbsd.e_tdev;
        let major = (dev >> 24) & 0xff;
        let minor = dev & 0xffffff;
        let fmt_content = if major == 16 {
            format!("s{:03}", minor)
        } else {
            String::from("")
        };
        let raw_content = fmt_content.clone();

        self.fmt_contents.insert(proc.pid, fmt_content);
        self.raw_contents.insert(proc.pid, raw_content);
    }

    tty_column!();
}

#[cfg(target_os = "freebsd")]
impl Column for Tty {
    fn add(&mut self, proc: &ProcessInfo) {
        let dev = proc.curr_proc.info.tdev;

        let mut buf = [0u8; 256];

        let name = std::ffi::CString::new("kern.devname").unwrap();
        let mut buf_size = std::mem::size_of::<[u8; 256]>();
        let buf_ptr = buf.as_mut_ptr();
        let dev_size = std::mem::size_of::<u64>();
        let dev_ptr: *const u64 = &dev;

        unsafe {
            libc::sysctlbyname(
                name.as_ptr(),
                buf_ptr as *mut libc::c_void,
                &mut buf_size,
                dev_ptr as *const libc::c_void,
                dev_size,
            );
        }

        let fmt_content = if let Ok(devname) = std::ffi::CStr::from_bytes_until_nul(&buf) {
            devname.to_string_lossy().into_owned()
        } else {
            String::from("")
        };
        let raw_content = fmt_content.clone();

        self.fmt_contents.insert(proc.pid, fmt_content);
        self.raw_contents.insert(proc.pid, raw_content);
    }

    tty_column!();
}

#[cfg(test)]
#[cfg(any(target_os = "linux", target_os = "android"))]
mod tests {
    use super::*;
    use crate::columns::{ConfigColumnKind, CONFIG_DEFAULT, CONFIG_LARGE};
    use crate::config::Config;
    use crate::Column;

    fn tty_with(names: &[(i32, &str)]) -> Tty {
        let mut tty = Tty::new(None);
        for (pid, name) in names {
            tty.fmt_contents.insert(*pid, (*name).to_string());
        }
        tty
    }

    #[test]
    fn tty_keyword_matches_whole_device_name_only() {
        let tty = tty_with(&[(1, "pts/1"), (10, "pts/10"), (0, "pts/0")]);
        assert!(tty.find_partial(1, "pts/1", false));
        assert!(tty.find_partial(10, "pts/10", false));
        assert!(tty.find_partial(0, "pts/0", false));
        // "pts/1" is a prefix of "pts/10"; the displayed name must not partial-match.
        assert!(
            !tty.find_partial(10, "pts/1", false),
            "pts/1 must not match pts/10"
        );
        assert!(!tty.find_partial(1, "pts", false));
        assert!(tty.find_exact(0, "pts/0", false));
        assert!(!tty.find_exact(10, "pts/1", false));
    }

    #[test]
    fn builtin_configs_search_tty() {
        for src in [CONFIG_DEFAULT, CONFIG_LARGE] {
            let config: Config = toml::from_str(src).unwrap();
            let tty = config
                .columns
                .iter()
                .find(|c| c.kind == ConfigColumnKind::Tty)
                .expect("Tty column");
            assert!(
                tty.nonnumeric_search,
                "Tty should be searched by keyword"
            );
        }
    }
}
