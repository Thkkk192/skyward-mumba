use anyhow::{Result, bail};

const LATEST: u8 = 0;

const CHALLENGE: usize = 1;
const USER: usize = 9;
const AUTHENTICATOR: usize = 17;
const KIND: usize = 25;
const WHEN: usize = 29;
const MAC: usize = 37;

const MAC_BYTES: usize = 32;
const BYTES: usize = MAC + MAC_BYTES;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub challenge: i64,

    pub user: i64,

    pub authenticator: i64,

    pub kind: i32,

    pub when: i64,

    pub mac: Vec<u8>,
}

impl Token {
    pub fn of(raw: &[u8]) -> Result<Token> {
        if raw.len() != BYTES {
            bail!(
                "the secure world's note is {} bytes, and {BYTES} is the length of one",
                raw.len()
            );
        }
        if raw[0] != LATEST {
            bail!(
                "the secure world's note is written in layout {}, and Skyward reads layout {LATEST}",
                raw[0]
            );
        }
        let own = |at: usize| i64::from_le_bytes(raw[at..at + 8].try_into().expect("eight bytes"));
        Ok(Token {
            challenge: own(CHALLENGE),
            user: own(USER),
            authenticator: own(AUTHENTICATOR),
            kind: i32::from_be_bytes(raw[KIND..KIND + 4].try_into().expect("four bytes")),
            when: i64::from_be_bytes(raw[WHEN..WHEN + 8].try_into().expect("eight bytes")),
            mac: raw[MAC..].to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note() -> Vec<u8> {
        let mut raw = vec![LATEST];
        raw.extend_from_slice(&7i64.to_le_bytes());
        raw.extend_from_slice(&0x253c_22c3_acbb_a741u64.to_le_bytes());
        raw.extend_from_slice(&9i64.to_le_bytes());
        raw.extend_from_slice(&1i32.to_be_bytes());
        raw.extend_from_slice(&1_700_000_000i64.to_be_bytes());
        raw.extend_from_slice(&[0xAB; MAC_BYTES]);
        raw
    }

    #[test]
    fn the_note_is_read_out_field_by_field() {
        let raw = note();
        assert_eq!(raw.len(), BYTES);
        let token = Token::of(&raw).unwrap();
        assert_eq!(token.challenge, 7);
        assert_eq!(
            token.user as u64, 0x253c_22c3_acbb_a741,
            "the secure world's own user, as it wrote it"
        );
        assert_eq!(token.authenticator, 9);
        assert_eq!(token.kind, 1);
        assert_eq!(
            token.when, 1_700_000_000,
            "the time, in the order the network uses"
        );
        assert_eq!(token.mac, vec![0xAB; MAC_BYTES]);
    }

    #[test]
    fn a_note_of_the_wrong_length_or_layout_is_an_error() {
        assert!(Token::of(&note()[..BYTES - 1]).is_err());
        assert!(Token::of(&[]).is_err());
        let mut later = note();
        later[0] = 1;
        assert!(Token::of(&later).is_err());
    }
}
