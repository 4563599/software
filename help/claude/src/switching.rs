use crate::{
    audit::guard,
    desktop,
    profiles::{Slot, Store, View},
};
use std::io::{self, Error};

fn commit(
    store: &Store,
    expected: &View,
    to: Slot,
    close: impl FnOnce() -> io::Result<()>,
    closed: impl Fn() -> io::Result<()>,
) -> io::Result<bool> {
    if !store.inspect()?.same_slots(expected) || expected.recovery {
        return Err(Error::other("账号资料状态已变化，请重新检查"));
    }
    if expected.current == Some(to) {
        return Ok(false);
    }
    close()?;
    let fresh = store.inspect()?;
    if !fresh.same_slots(expected) {
        return Err(Error::other("账号资料位置已变化，已停止切换"));
    }
    store.switch(&fresh, to, closed)?;
    Ok(true)
}

pub fn run(store: Store, expected: View, to: Slot) -> io::Result<String> {
    if desktop::discover()? != store {
        return Err(Error::other("客户端路径已改变，请刷新"));
    }
    let client = desktop::Client::for_profile(&store)?;
    switch_and_open(
        &store,
        to,
        guard::path_ready,
        || {
            commit(
                &store,
                &expected,
                to,
                guard::close_for_switch,
                desktop::ensure_closed,
            )
        },
        || client.open(),
    )
}

fn switch_and_open(
    store: &Store,
    to: Slot,
    online: impl Fn() -> bool,
    switch: impl FnOnce() -> io::Result<bool>,
    open: impl FnOnce() -> io::Result<()>,
) -> io::Result<String> {
    if !online() {
        return Err(Error::other(
            "代理、TUN 或绑定出口 IP 未通过复查，未切换账号",
        ));
    }
    let changed = switch()?;
    let current = store.inspect()?;
    if current.recovery || current.current != Some(to) {
        return Err(Error::other("无法确认当前账号，未启动 Claude"));
    }
    let status = if changed {
        format!("已切换到账号 {}", to.label())
    } else {
        format!("当前为账号 {}", to.label())
    };
    if !online() {
        return Err(Error::other(format!(
            "{status}，网络状态已变化，未启动 Claude"
        )));
    }
    open().map_err(|e| Error::other(format!("{status}，启动 Claude 失败：{e}")))?;
    Ok(format!("{status}，正在打开 Claude"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn open_once_only_after_selected_slot_is_live() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path().join("Claude"));
        std::fs::create_dir(&store.live).unwrap();
        let opened = Cell::new(0);
        for target in [Slot::A, Slot::B, Slot::C, Slot::D, Slot::A] {
            let before = store.inspect().unwrap();
            let closed = Cell::new(false);
            switch_and_open(
                &store,
                target,
                || true,
                || {
                    commit(
                        &store,
                        &before,
                        target,
                        || {
                            closed.set(true);
                            Ok(())
                        },
                        || Ok(()),
                    )
                },
                || {
                    assert_eq!(store.inspect()?.current, Some(target));
                    opened.set(opened.get() + 1);
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(closed.get(), before.current != Some(target));
        }
        assert_eq!(opened.get(), 5);
    }

    #[test]
    fn interrupted_switch_or_lost_connection_never_launches() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path().join("Claude"));
        std::fs::create_dir(&store.live).unwrap();
        let no_open = || panic!("should not launch");
        assert!(switch_and_open(&store, Slot::B, || false, || panic!("offline"), no_open).is_err());
        assert!(
            switch_and_open(
                &store,
                Slot::B,
                || true,
                || Err(Error::other("failed")),
                no_open
            )
            .is_err()
        );
        assert!(switch_and_open(&store, Slot::B, || true, || Ok(true), no_open).is_err());
        let online = Cell::new(true);
        assert!(
            switch_and_open(
                &store,
                Slot::A,
                || online.replace(false),
                || Ok(false),
                no_open
            )
            .is_err()
        );
        let failed = switch_and_open(
            &store,
            Slot::A,
            || true,
            || Ok(false),
            || Err(Error::other("synthetic activation failure")),
        )
        .unwrap_err();
        assert!(
            failed
                .to_string()
                .contains("当前为账号 A，启动 Claude 失败")
        );
    }

    #[test]
    fn no_op_and_failed_shutdown_do_not_switch_directories() {
        let folder = tempfile::tempdir().unwrap();
        let live = folder.path().join("Claude");
        std::fs::create_dir(&live).unwrap();
        std::fs::write(live.join("fixture"), "synthetic").unwrap();
        let store = Store::new(live);
        let view = store.inspect().unwrap();
        assert!(
            !commit(
                &store,
                &view,
                Slot::A,
                || panic!("active slot must not close Claude"),
                || Ok(())
            )
            .unwrap()
        );
        assert!(
            commit(
                &store,
                &view,
                Slot::B,
                || Err(Error::other("close failed")),
                || Ok(())
            )
            .is_err()
        );
        assert!(store.inspect().unwrap().same_slots(&view));
        assert!(commit(&store, &view, Slot::B, || Ok(()), || Ok(())).unwrap());
        assert_eq!(store.inspect().unwrap().current, Some(Slot::B));
    }
}
