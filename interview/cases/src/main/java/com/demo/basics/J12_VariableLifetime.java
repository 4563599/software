package com.demo.basics;

import java.lang.ref.WeakReference;

/**
 * J12 成员变量、局部变量、静态变量，什么时候创建、什么时候回收
 * 场景：打开一个页面再关掉，看它的数据还在不在。
 * 看什么：局部变量每次都是新的；成员变量跟着对象走；静态变量一直在，被它拿住的对象也回收不了。
 */
public class J12_VariableLifetime {

    static class Page {
        static int opened;                      // 静态变量：类加载时创建，一般到程序结束才没
        static Object keeper;                   // 危险：静态变量拿着谁，谁就回收不了
        int clicks;                             // 成员变量：new 的时候创建，默认是 0
        final byte[] picture = new byte[1024 * 1024];

        Page() { opened++; }

        int click() {
            int local = 0;                      // 局部变量：每次进方法都重新创建，方法结束就没了
            local++;                            // 局部变量没有默认值，不写 = 0 会编译报错
            clicks++;
            return local;
        }
    }

    static boolean collected(WeakReference<?> reference) throws InterruptedException {
        for (int i = 0; i < 20 && reference.get() != null; i++) { Runtime.getRuntime().gc(); Thread.sleep(20); }
        return reference.get() == null;
    }

    public static void main(String[] args) throws Exception {
        System.out.println("== 同一个页面点 3 次 ==");
        Page page = new Page();
        for (int i = 1; i <= 3; i++) System.out.println("  第 " + i + " 次：局部变量=" + page.click() + "，成员变量=" + page.clicks);

        System.out.println("\n== 再开一个页面 ==");
        Page second = new Page();
        System.out.println("  新页面的成员变量=" + second.clicks + "（重新开始），静态变量 opened=" + Page.opened + "（接着加）");

        System.out.println("\n== 关掉页面后，内存回收了吗 ==");
        WeakReference<Page> first = new WeakReference<>(page);  // 弱引用不影响回收，用来观察
        page = null;                                            // 没人用了
        System.out.println("  没人拿着的页面，回收了吗？" + collected(first));

        WeakReference<Page> leaked = new WeakReference<>(second);
        Page.keeper = second;                                   // 被静态变量拿住
        second = null;
        System.out.println("  被静态变量拿着的页面，回收了吗？" + collected(leaked) + "  ← 这就是内存泄漏");
        Page.keeper = null;                                     // 关键：用完置空
        System.out.println("  静态变量置空后，回收了吗？" + collected(leaked));
    }
}
