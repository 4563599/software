use windows_sys::Win32::{
    Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_SUCCESS, GlobalFree},
    Globalization::GetUserDefaultLocaleName,
    NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp},
    Networking::WinHttp::{
        WINHTTP_CURRENT_USER_IE_PROXY_CONFIG, WinHttpGetIEProxyConfigForCurrentUser,
    },
    System::Time::*,
};

pub(crate) fn timezone() -> String {
    let mut info = DYNAMIC_TIME_ZONE_INFORMATION::default();
    if unsafe { GetDynamicTimeZoneInformation(&mut info) } == TIME_ZONE_ID_INVALID {
        return "未知".into();
    }
    let name = String::from_utf16_lossy(&info.TimeZoneKeyName);
    name.trim_end_matches('\0').to_owned()
}

pub(crate) fn locale() -> String {
    let mut name = [0u16; 85];
    let len = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    if len <= 1 {
        return "未知".into();
    }
    String::from_utf16_lossy(&name[..len as usize - 1])
}

fn proxy() -> String {
    let mut config = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG::default();
    let mut modes = vec![];
    // Only report which modes exist. Never dereference URLs, credentials or exceptions.
    unsafe {
        if WinHttpGetIEProxyConfigForCurrentUser(&mut config) == 0 {
            return "未知".into();
        }
        if config.fAutoDetect != 0 {
            modes.push("自动检测");
        }
        if !config.lpszAutoConfigUrl.is_null() {
            modes.push("PAC");
        }
        if !config.lpszProxy.is_null() {
            modes.push("手动代理");
        }
        for ptr in [
            config.lpszAutoConfigUrl,
            config.lpszProxy,
            config.lpszProxyBypass,
        ] {
            if !ptr.is_null() {
                GlobalFree(ptr.cast());
            }
        }
    }
    if modes.is_empty() {
        "未设置".into()
    } else {
        modes.join(" / ")
    }
}

#[derive(Default)]
pub(crate) struct Adapters {
    up: usize,
    tunnel: usize,
    dns: usize,
    ipv6: usize,
    pub tun: bool,
}

pub(crate) fn interfaces() -> Option<Adapters> {
    let mut size = 15_360u32;
    for _ in 0..3 {
        if size == 0 || size > 4_194_304 {
            return None;
        }
        let mut storage = vec![0u64; (size as usize).div_ceil(8)];
        let mut ptr = storage.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        let flags = GAA_FLAG_SKIP_ANYCAST
            | GAA_FLAG_SKIP_MULTICAST
            | GAA_FLAG_INCLUDE_ALL_INTERFACES
            | GAA_FLAG_SKIP_FRIENDLY_NAME;
        // The linked list points into storage and is consumed before it can move.
        unsafe {
            match GetAdaptersAddresses(0, flags, std::ptr::null(), ptr, &mut size) {
                ERROR_BUFFER_OVERFLOW => continue,
                ERROR_SUCCESS => (),
                _ => return None,
            }
            let mut result = Adapters::default();
            while let Some(row) = ptr.as_ref() {
                if row.OperStatus == IfOperStatusUp && row.IfType != IF_TYPE_SOFTWARE_LOOPBACK {
                    let mut which = String::new();
                    if !row.Description.is_null() {
                        let mut len = 0;
                        while len < 512 && *row.Description.add(len) != 0 {
                            len += 1;
                        }
                        which = String::from_utf16_lossy(std::slice::from_raw_parts(
                            row.Description,
                            len,
                        ))
                        .to_ascii_lowercase();
                    }
                    result.tun |= ["tap", "tun", "wireguard", "vpn", "tailscale"]
                        .iter()
                        .any(|s| which.contains(s));
                    let mut addr = row.FirstUnicastAddress;
                    while let Some(unicast) = addr.as_ref() {
                        use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
                        let sa = unicast.Address;
                        if !sa.lpSockaddr.is_null()
                            && sa.iSockaddrLength as usize >= size_of::<SOCKADDR_IN>()
                            && (*sa.lpSockaddr).sa_family == AF_INET
                        {
                            let ip = (*sa.lpSockaddr.cast::<SOCKADDR_IN>())
                                .sin_addr
                                .S_un
                                .S_addr
                                .to_ne_bytes();
                            result.tun |= ip[..2] == [198, 18];
                        }
                        addr = unicast.Next;
                    }
                    result.up += 1;
                    result.tunnel += usize::from(row.IfType == IF_TYPE_TUNNEL);
                    result.dns += usize::from(!row.FirstDnsServerAddress.is_null());
                    result.ipv6 += usize::from(row.Anonymous2.Flags & IP_ADAPTER_IPV6_ENABLED != 0);
                }
                ptr = row.Next;
            }
            return Some(result);
        }
    }
    None
}

pub fn report() -> String {
    let net = match interfaces() {
        Some(a) => format!(
            "已连接的网卡：{}\nWindows 隧道接口：{}\n配置 DNS 的网卡：{}\n已连接且启用 IPv6 的网卡：{}",
            a.up, a.tunnel, a.dns, a.ipv6
        ),
        None => "网卡状态未知".into(),
    };
    let client = crate::desktop::ensure_closed()
        .map_or_else(|e| e.to_string(), |_| "未检测到同名进程".into());
    format!(
        "本机检查 · 离线\n\n客户端：{client}\n系统时区：{}\n地区格式：{}\n系统代理：{}\n\n{net}\n\n未验证公网出口、实际路由、DNS 泄漏或账号状态。",
        timezone(),
        locale(),
        proxy()
    )
}
