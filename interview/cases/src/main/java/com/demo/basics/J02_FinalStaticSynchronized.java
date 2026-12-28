package com.demo.basics;

import java.util.ArrayList;
import java.util.List;

/**
 * J02 final、static、synchronized
 * 场景：充电订单。订单号不能改（final），总订单数大家共用（static），两个人同时下单不能算错（synchronized）。
 * 看什么：final 的列表仍然能加东西；static 所有对象共用一份；不加 synchronized 数量会少。
 */
public class J02_FinalStaticSynchronized {

    static class Order {
        // static：属于类，所有订单共用一份
        static int total;
        // final：赋值一次后不能再改
        final int id;
        final List<String> notes = new ArrayList<>();

        Order() { id = ++total; }
    }

    static class Counter {
        int wrong, right;

        // 其实是三步：读、加一、写回，中间会被别人插队
        void addWrong() { wrong++; }

        // 关键：同一时间只让一个线程进来
        synchronized void addRight() { right++; }
    }

    public static void main(String[] args) throws Exception {
        System.out.println("== static：两个对象看到的是同一份 ==");
        // ① 建两个订单：total 是 static，先变成 1，再变成 2
        Order a = new Order(), b = new Order();
        System.out.println("  a.id=" + a.id + "，b.id=" + b.id + "，Order.total=" + Order.total);

        System.out.println("\n== final：管的是“不能换成别的”，不是“里面不能变” ==");
        // 可以：列表还是那个列表，只是里面多了一条
        a.notes.add("改成晚上充");
        System.out.println("  final 的列表照样能加：" + a.notes);
        System.out.println("  a.id = 5;               编译报错：不能给 final 变量再赋值");
        System.out.println("  a.notes = new ArrayList 编译报错：不能换成另一个列表");

        System.out.println("\n== synchronized：4 个线程各加 5 万次，应该是 200000 ==");
        Counter counter = new Counter();
        Thread[] threads = new Thread[4];
        for (int i = 0; i < threads.length; i++) {
            threads[i] = new Thread(() -> {
                // ② 4 个线程同时调这两个方法：wrong 没有锁，right 有锁
                for (int n = 0; n < 50_000; n++) { counter.addWrong(); counter.addRight(); }
            });
            threads[i].start();
        }
        // 等 4 个线程都加完，再看结果
        for (Thread thread : threads) thread.join();
        System.out.println("  不加 synchronized：" + counter.wrong + "（少了 " + (200_000 - counter.wrong) + "）");
        System.out.println("  加了 synchronized：" + counter.right);
    }
}
