package com.demo.patterns;

import java.util.*;

/**
 * D05 建造者模式，以及单例、工厂、建造者怎么选
 * 场景：弹一个对话框，标题、内容、按钮、能不能点外面关闭，有的要有的不要。
 * 看什么：一长串参数很容易写错位置，编译器也发现不了；建造者写法一眼看懂，还能检查。
 */
public class D05_BuilderAndChoice {
    static class Dialog {
        final String title, message, ok, cancel; final boolean cancelable;

        /** 坏写法：5 个参数，前 4 个都是 String，写反了也能编译 */
        Dialog(String title, String message, String ok, String cancel, boolean cancelable) {
            this.title = title; this.message = message; this.ok = ok; this.cancel = cancel; this.cancelable = cancelable;
        }

        static class Builder {
            // 必须有的，放在构造方法里
            private final String title;
            // 可有可无的，给默认值
            private String message, ok = "确定", cancel;
            private boolean cancelable = true;

            Builder(String title) { this.title = title; }
            // 关键：返回自己，才能一直点下去
            Builder message(String value) { message = value; return this; }
            Builder cancel(String value) { cancel = value; return this; }
            Builder cancelable(boolean value) { cancelable = value; return this; }

            Dialog build() {
                if (!cancelable && ok == null && cancel == null) throw new IllegalStateException("没有按钮又不能关闭，用户就出不去了");
                // 造好之后不能再改
                return new Dialog(title, message, ok, cancel, cancelable);
            }
        }

        void show() {
            System.out.println("  +--------------------------");
            System.out.println("  | " + title);
            if (message != null) System.out.println("  | " + message);
            System.out.println("  | " + (cancel == null ? "" : "[" + cancel + "] ") + "[" + ok + "]" + (cancelable ? "" : "  点外面不能关闭"));
            System.out.println("  +--------------------------");
        }
    }

    /** 三种放在一起用：单例管唯一，工厂管选哪种，建造者管怎么拼 */
    enum Dialogs {
        // 单例
        INSTANCE;
        // 工厂
        Dialog create(String kind, String text) {
            switch (kind) {
                // 建造者
                case "提示": return new Dialog.Builder("提示").message(text).build();
                case "危险": return new Dialog.Builder("注意").message(text).cancel("取消").cancelable(false).build();
                default: throw new IllegalArgumentException(kind);
            }
        }
    }

    public static void main(String[] args) {
        System.out.println("== 坏写法：按钮文字写反了，编译不报错 ==");
        // ① 四个文字挨在一起，“取消”和“删除”写反了
        new Dialog("删除设备", "删除后不能恢复", "取消", "删除", false).show();

        System.out.println("\n== 建造者：写的是什么一眼就知道，不需要的不写 ==");
        // ② 每个值前面都有名字，不需要的不写
        new Dialog.Builder("删除设备").message("删除后不能恢复").cancel("取消").cancelable(false).build().show();

        System.out.println("\n== 三种一起用 ==");
        // ③ 只说要“提示”，里面怎么拼不用管
        Dialogs.INSTANCE.create("提示", "充电完成").show();

        System.out.println("\n== 怎么选 ==");
        System.out.println("  全局只要一个，比如蓝牙管理器          → 单例（案例 D01）");
        System.out.println("  有好几种，按类型选一种                → 工厂（案例 D03）");
        System.out.println("  只有一种，但是可选的参数很多           → 建造者；Kotlin 用默认参数就行");
    }
}
