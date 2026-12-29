// GPUI 0.2.2 pulls in zed-async-tar, which requests xattr 0.2.3.
// That version relies on libc::ENOATTR on Linux. Forward the only API
// used by zed-async-tar to the maintained implementation already used by tar.
pub use xattr_current::set;
