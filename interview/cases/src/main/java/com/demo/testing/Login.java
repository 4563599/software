package com.demo.testing;

/** 案例 U01 要测试的类：登录。用 MVP 写，所以不需要手机就能测（对比案例 A54） */
public class Login {
    public interface View { void show(String text); }
    public interface Api { boolean check(String name, String password); }

    private final View view;
    private final Api api;

    public Login(View view, Api api) { this.view = view; this.api = api; }      // 关键：要用的东西从外面传进来，测试时就能换成假的

    public void click(String name, String password) {
        if (name.isBlank()) { view.show("名字不能为空"); return; }
        view.show(api.check(name, password) ? "你好，" + name : "密码错误");
    }
}
