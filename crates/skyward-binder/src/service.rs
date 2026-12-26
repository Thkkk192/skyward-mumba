#![cfg_attr(not(target_os = "android"), allow(dead_code))]

#[cfg(target_os = "android")]
use crate::parcel::Parcel;
#[cfg(target_os = "android")]
use crate::status;
use anyhow::{Context, Result};

const DIRECTORY: &str = "android.os.IServiceManager";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Methods {
    check_service: u32,

    add_service: u32,

    list_services: u32,

    is_declared: u32,
}

const LOOKUPS_DECLARED: u32 = 36;

fn methods_of(sdk: u32) -> Methods {
    match sdk >= LOOKUPS_DECLARED {
        true => Methods {
            check_service: 3,
            add_service: 5,
            list_services: 6,
            is_declared: 9,
        },
        false => Methods {
            check_service: 2,
            add_service: 3,
            list_services: 4,
            is_declared: 7,
        },
    }
}

const SDK: &str = "ro.build.version.sdk";

fn methods() -> Result<Methods> {
    let sdk = skyward_sys::prop(SDK).with_context(|| format!("the recovery says no {SDK}"))?;
    Ok(methods_of(
        sdk.parse().with_context(|| format!("{SDK} is {sdk:?}"))?,
    ))
}

const DUMP_PRIORITY_ALL: i32 = 0b1111;
const DUMP_PRIORITY_DEFAULT: i32 = 0b1000;

const DEBUG_PID: u32 = u32::from_be_bytes(*b"_PID");

const INTERFACE: u32 = u32::from_be_bytes(*b"_NTF");

const INTERFACE_VERSION: u32 = 0x00ff_ffff;

#[cfg(target_os = "android")]
pub fn version(service: &crate::driver::Handle, interface: &str) -> Result<i32> {
    let what = format!("ask which version of {interface} is served");
    let reply = service
        .transact(INTERFACE_VERSION, &Parcel::call(interface))
        .with_context(|| what.clone())?;
    let mut read = reply.read();
    status::ok(&mut read).with_context(|| what.clone())?;
    read.i32().with_context(|| what)
}

#[cfg(target_os = "android")]
pub fn find<'a>(
    binder: &'a crate::driver::Binder,
    name: &str,
) -> Result<Option<crate::driver::Handle<'a>>> {
    let directory = binder.directory()?;
    let mut call = Parcel::call(DIRECTORY);
    call.string(name);
    let reply = directory
        .transact(methods()?.check_service, &call)
        .with_context(|| format!("look up {name}"))?;
    let mut read = reply.read();
    status::ok(&mut read).with_context(|| format!("look up {name}"))?;
    match read
        .object()
        .with_context(|| format!("read what the directory answered for {name}"))?
    {
        Some(handle) => Ok(Some(crate::driver::Handle::hold(binder, handle)?)),
        None => Ok(None),
    }
}

#[cfg(target_os = "android")]
pub fn add(binder: &crate::driver::Binder, name: &str, number: u64) -> Result<()> {
    let directory = binder.directory()?;
    let mut call = Parcel::call(DIRECTORY);
    call.string(name);
    call.object(number);
    call.bool(false);
    call.i32(DUMP_PRIORITY_DEFAULT);
    let reply = directory
        .transact(methods()?.add_service, &call)
        .with_context(|| format!("register {name}"))?;
    status::ok(&mut reply.read()).with_context(|| format!("register {name}"))
}

#[cfg(target_os = "android")]
pub fn names(binder: &crate::driver::Binder) -> Result<Vec<String>> {
    let directory = binder.directory()?;
    let mut call = Parcel::call(DIRECTORY);
    call.i32(DUMP_PRIORITY_ALL);
    let reply = directory
        .transact(methods()?.list_services, &call)
        .context("list what has registered")?;
    let mut read = reply.read();
    status::ok(&mut read).context("list what has registered")?;
    let count = read.i32().context("read how many have registered")?;
    anyhow::ensure!(count >= 0, "the directory says {count} have registered");
    (0..count)
        .map(|_| read.string().context("read a registered name"))
        .collect()
}

#[cfg(target_os = "android")]
pub fn pid(service: &crate::driver::Handle) -> Result<u32> {
    let reply = service
        .transact(DEBUG_PID, &Parcel::default())
        .context("ask which process serves an object")?;
    let pid = reply
        .read()
        .i32()
        .context("read which process serves an object")?;
    u32::try_from(pid).with_context(|| format!("an object says process {pid} serves it"))
}

#[cfg(target_os = "android")]
pub fn interface(service: &crate::driver::Handle) -> Result<String> {
    let reply = service
        .transact(INTERFACE, &Parcel::default())
        .context("ask which interface an object serves")?;
    reply
        .read()
        .string()
        .context("read which interface an object serves")
}

#[cfg(target_os = "android")]
pub fn declared(binder: &crate::driver::Binder, name: &str) -> Result<bool> {
    let directory = binder.directory()?;
    let mut call = Parcel::call(DIRECTORY);
    call.string(name);
    let reply = directory
        .transact(methods()?.is_declared, &call)
        .with_context(|| format!("ask whether {name} is described"))?;
    let mut read = reply.read();
    status::ok(&mut read).with_context(|| format!("ask whether {name} is described"))?;
    read.bool()
        .with_context(|| format!("read whether {name} is described"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_directory_of_android_16_numbers_its_methods_two_and_four_further_on() {
        assert_eq!(
            methods_of(33),
            Methods {
                check_service: 2,
                add_service: 3,
                list_services: 4,
                is_declared: 7
            },
            "the 13 Ultra's recovery"
        );
        assert_eq!(methods_of(35), methods_of(33));
        assert_eq!(
            methods_of(36),
            Methods {
                check_service: 3,
                add_service: 5,
                list_services: 6,
                is_declared: 9
            },
            "the 17 Ultra's recovery"
        );
        assert_eq!(methods_of(37), methods_of(36));
    }
}
