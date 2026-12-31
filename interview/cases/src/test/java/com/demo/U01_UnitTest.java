package com.demo;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertThrows;

import com.demo.testing.Login;
import com.demo.testing.Price;
import java.util.ArrayList;
import java.util.List;
import org.junit.Before;
import org.junit.Test;

/**
 * U01 单元测试
 * 场景：改了一行算钱的代码，怎么知道以前对的有没有被改坏？
 * 看什么：不开手机，1 秒内全部检查一遍；代码改坏了，会告诉你哪一条、应该是多少、实际是多少。
 */
public class U01_UnitTest {
    // ---------- 算钱：最值得测，尤其是边界 ----------
    // 关键：边界最容易错
    @Test public void 正好60分钟_不收停车费() { assertEquals(15.0, Price.total(10, 60), 0.001); }
    @Test public void 多1分钟_按1小时收() { assertEquals(20.0, Price.total(10, 61), 0.001); }
    @Test public void 多60分钟_还是1小时() { assertEquals(20.0, Price.total(10, 120), 0.001); }
    @Test public void 负数_要报错() { assertThrows(IllegalArgumentException.class, () -> Price.total(-1, 10)); }

    // ---------- 登录：把界面和网络都换成假的 ----------
    private final List<String> screen = new ArrayList<>();
    private int calls;
    private Login login;

    @Before public void 每个测试之前都会执行() {
        // 关键：假的界面、假的服务器，几行就够
        login = new Login(screen::add, (name, password) -> { calls++; return password.equals("ok"); });
    }

    @Test public void 密码对_打招呼() { login.click("小明", "ok"); assertEquals(List.of("你好，小明"), screen); }
    @Test public void 密码错_有提示() { login.click("小明", "123"); assertEquals(List.of("密码错误"), screen); }
    @Test public void 名字为空_不要去请求服务器() { login.click(" ", "ok"); assertEquals(0, calls); }
}
