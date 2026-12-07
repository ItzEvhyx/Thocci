//! Authenticate capture IPC with the kernel's peer audit token and Security.framework.
//! A Unix UID is only an account boundary, not an application identity.
use crate::{Error, Result};
use core_foundation::{
    base::{CFType, CFTypeRef, TCFType},
    data::CFData,
    dictionary::{CFDictionary, CFDictionaryRef},
    string::{CFString, CFStringRef},
};
use std::{os::fd::AsRawFd, os::unix::net::UnixStream, ptr};

#[link(name = "Security", kind = "framework")]
extern "C" {
    static kSecGuestAttributeAudit: CFStringRef;
    static kSecCodeInfoUnique: CFStringRef;
    fn SecCodeCopySelf(flags: u32, code: *mut CFTypeRef) -> i32;
    fn SecCodeCopyDesignatedRequirement(
        code: CFTypeRef,
        flags: u32,
        requirement: *mut CFTypeRef,
    ) -> i32;
    fn SecCodeCopyGuestWithAttributes(
        host: CFTypeRef,
        attributes: CFDictionaryRef,
        flags: u32,
        code: *mut CFTypeRef,
    ) -> i32;
    fn SecCodeCheckValidity(code: CFTypeRef, flags: u32, requirement: CFTypeRef) -> i32;
    fn SecCodeCopySigningInformation(
        code: CFTypeRef,
        flags: u32,
        information: *mut CFTypeRef,
    ) -> i32;
}

fn security_error() -> Error {
    Error::new(
        "Input capture requires the same trusted Thocci executable on both sides. \
         Quit Thocci and its audio daemon, then reopen the same app build. \
         Unsigned or unverifiable capture peers are not accepted.",
    )
}

fn copy_security_object(copy: impl FnOnce(*mut CFTypeRef) -> i32) -> Result<CFType> {
    let mut object = ptr::null();
    if copy(&mut object) != 0 || object.is_null() {
        return Err(security_error());
    }
    // SAFETY: Successful Security Copy APIs return a retained CF object.
    Ok(unsafe { CFType::wrap_under_create_rule(object) })
}

fn code_hash(code: &CFType) -> Result<Vec<u8>> {
    // kSecCSSigningInformation = 1 << 1, from Security/SecCode.h.
    let info = copy_security_object(|out| unsafe {
        SecCodeCopySigningInformation(code.as_CFTypeRef(), 1 << 1, out)
    })?;
    // SAFETY: The successful API returns a CFDictionary; its values are CF types.
    let info = unsafe {
        CFDictionary::<CFString, CFType>::wrap_under_get_rule(info.as_CFTypeRef().cast())
    };
    let key = unsafe { CFString::wrap_under_get_rule(kSecCodeInfoUnique) };
    let value = info.find(&key).ok_or_else(security_error)?;
    let data = value.downcast::<CFData>().ok_or_else(security_error)?;
    if data.bytes().is_empty() {
        return Err(security_error());
    }
    Ok(data.bytes().to_vec())
}

pub(super) fn authorize_peer(stream: &UnixStream) -> Result<()> {
    let mut uid = 0;
    let mut gid = 0;
    // SAFETY: The stream owns a live fd and both output pointers are valid.
    if unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) } != 0
        || uid != unsafe { libc::geteuid() }
    {
        return Err(security_error());
    }

    // Unlike a peer-supplied
    // PID/path, this kernel token also binds the process generation (no PID reuse).
    let mut token = [0_u8; 32]; // audit_token_t: eight native uint32_t values.
    let mut len = token.len() as libc::socklen_t;
    // SAFETY: token and len are writable buffers of the advertised size.
    if unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_LOCAL,
            libc::LOCAL_PEERTOKEN,
            token.as_mut_ptr().cast(),
            &mut len,
        )
    } != 0
        || len as usize != token.len()
    {
        return Err(security_error());
    }

    // Derive trust from our own running signed image, never from a requirement,
    // name, executable path, role, or hash supplied by the peer. Ad-hoc builds
    // use their code hash; signed builds use their designated signing identity.
    let own = copy_security_object(|out| unsafe { SecCodeCopySelf(0, out) })?;
    let requirement = copy_security_object(|out| unsafe {
        SecCodeCopyDesignatedRequirement(own.as_CFTypeRef(), 0, out)
    })?;
    // CopyDesignatedRequirement alone does not validate the source image.
    if unsafe { SecCodeCheckValidity(own.as_CFTypeRef(), 0, requirement.as_CFTypeRef()) } != 0 {
        return Err(security_error());
    }

    // SAFETY: This framework constant is a process-lifetime CFString.
    let key = unsafe { CFString::wrap_under_get_rule(kSecGuestAttributeAudit) };
    let data = CFData::from_buffer(&token);
    let attributes = CFDictionary::from_CFType_pairs(&[(key.as_CFType(), data.as_CFType())]);
    let peer = copy_security_object(|out| unsafe {
        SecCodeCopyGuestWithAttributes(ptr::null(), attributes.as_concrete_TypeRef(), 0, out)
    })?;
    // Dynamic validation checks the actual process, its signature, and our
    // requirement. No unsigned, same-UID, or development bypass is permitted.
    if unsafe { SecCodeCheckValidity(peer.as_CFTypeRef(), 0, requirement.as_CFTypeRef()) } != 0 {
        return Err(security_error());
    }
    // Also pin the build, so an older signed Thocci broker with weaker checks
    // cannot be substituted just because it has the same signing identifier.
    if code_hash(&own)? != code_hash(&peer)? {
        return Err(security_error());
    }
    Ok(())
}
