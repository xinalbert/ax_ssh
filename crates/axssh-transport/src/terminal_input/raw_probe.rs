pub(crate) const BYTES: &[u8] = b"x\x1b\r\n\xe4\xbd\xa0\x03\x00";
const EXPECTED_HEX: &[u8] = b"781b0d0ae4bda00300";
const READY: &[u8] = b"AXSSH_RAW_READY";
const RESTORED: &[u8] = b"AXSSH_RAW_RESTORED";

pub(crate) const COMMAND: &[u8] = concat!(
    r#"saved=$(stty -g) || exit 1; trap 'stty "$saved"' EXIT; "#,
    r#"stty raw -echo || exit 1; printf '%s_%s' AXSSH_RAW READY; "#,
    r#"dd bs=1 count=9 2>/dev/null | od -An -v -tx1 | tr -d ' \n'; "#,
    r#"stty "$saved" || exit 1; trap - EXIT; "#,
    r#"[ "$(stty -g)" = "$saved" ] || exit 1; printf '%s_%s\n' AXSSH_RAW RESTORED; exit"#,
    "\n",
)
.as_bytes();

#[derive(Default)]
pub(crate) struct RawProbe {
    output: Vec<u8>,
    sent: bool,
}

impl RawProbe {
    pub(crate) fn append(&mut self, bytes: &[u8]) -> bool {
        assert!(self.output.len() + bytes.len() < 8192);
        self.output.extend_from_slice(bytes);
        if !self.sent && contains(&self.output, READY) {
            self.sent = true;
            return true;
        }
        false
    }

    pub(crate) fn verify(self) {
        let result: Vec<_> = [READY, EXPECTED_HEX, RESTORED].concat();
        assert!(
            self.sent && contains(&self.output, &result),
            "expected exact raw bytes and restored termios, got {:?}",
            String::from_utf8_lossy(&self.output)
        );
    }
}

fn contains(bytes: &[u8], pattern: &[u8]) -> bool {
    bytes.windows(pattern.len()).any(|window| window == pattern)
}
