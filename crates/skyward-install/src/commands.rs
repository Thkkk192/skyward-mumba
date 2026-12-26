use std::ffi::{OsStr, OsString};
use std::io::{self, Read, Write};

mod avbctl;
mod resetprop;
mod sevenzip;
mod unzip;
mod zstandard;

const CHUNK: usize = 1 << 20;

struct Io<'a> {
    input: &'a mut dyn Read,
    output: &'a mut dyn Write,
    errors: &'a mut dyn Write,
}

type Command = fn(&[OsString], &mut Io) -> i32;

fn command(name: &OsStr) -> Option<Command> {
    match name.to_str()? {
        "7za" => Some(sevenzip::run),
        "avbctl" => Some(avbctl::run),
        "resetprop" => Some(resetprop::run),
        "unzip" => Some(unzip::run),
        "zstd" => Some(zstandard::run),
        _ => None,
    }
}

pub fn run(name: &OsStr, args: &[OsString]) -> Option<i32> {
    let command = command(name)?;

    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
    let (stdin, stdout, stderr) = (io::stdin(), io::stdout(), io::stderr());
    let (mut input, mut output, mut errors) = (stdin.lock(), stdout.lock(), stderr.lock());
    Some(command(
        args,
        &mut Io {
            input: &mut input,
            output: &mut output,
            errors: &mut errors,
        },
    ))
}

#[derive(Debug)]
enum Failed {
    Reading(io::Error),
    Writing(io::Error),
}

fn copy(from: &mut dyn Read, to: &mut dyn Write) -> Result<u64, Failed> {
    let mut chunk = vec![0; CHUNK];
    let mut copied = 0;
    loop {
        let read = match from.read(&mut chunk) {
            Ok(0) => return Ok(copied),
            Ok(read) => read,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(Failed::Reading(e)),
        };
        to.write_all(&chunk[..read]).map_err(Failed::Writing)?;
        copied += read as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn every_command_the_ramdisk_links_is_one_this_binary_runs() {
        for link in skyward_config::ramdisk::COMMANDS {
            let name = Path::new(link).file_name().expect("a link has a name");
            assert!(command(name).is_some(), "{link}");
        }
        assert!(command(OsStr::new("recovery")).is_none());
        assert!(
            command(OsStr::new("zipinfo")).is_none(),
            "the stock recovery's own answers to that name"
        );
    }
}
