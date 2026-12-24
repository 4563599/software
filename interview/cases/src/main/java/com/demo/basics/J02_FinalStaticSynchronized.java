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
        static int total;                       // static：属于类，所有订单共用一份
        final int id;                           // final：赋值一次后不能再改
        final List<String> notes = new ArrayList<>();

        Order() { id = ++total; }
    }

    static class Counter {
        int wrong, right;

        void addWrong() { wrong++; }            // 其实是三步：读、加一、写回，中间会被别人插队

        synchronized void addRight() { right++; }   // 关键：同一时间只让一个线程进来
    }

    public static void main(String[] args) throws Exception {
        System.out.println("== static：两个对象看到的是同一份 ==");
        Order a = new Order(), b = new Order();
        System.out.println("  a.id=" + a.id + "，b.id=" + b.id + "，Order.total=" + Order.total);

        System.out.println("\n== final：管的是“不能换成别的”，不是“里面不能变” ==");
        a.notes.add("改成晚上充");               // 可以：列表还是那个列表，只是里面多了一条
        System.out.println("  final 的列表照样能加：" + a.notes);
        System.out.println("  a.id = 5;               编译报错：不能给 final 变量再赋值");
        System.out.println("  a.notes = new ArrayList 编译报错：不能换成另一个列表");

        System.out.println("\n== synchronized：4 个线程各加 5 万次，应该是 200000 ==");
        Counter counter = new Counter();
        Thread[] threads = new Thread[4];
        for (int i = 0; i < threads.length; i++) {
            threads[i] = new Thread(() -> {
                for (int n = 0; n < 50_000; n++) { counter.addWrong(); counter.addRight(); }
            });
            threads[i].start();
        }
        for (Thread thread : threads) thread.join();
        System.out.println("  不加 synchronized：" + counter.wrong + "（少了 " + (200_000 - counter.wrong) + "）");
        System.out.println("  加了 synchronized：" + counter.right);
    }
}
