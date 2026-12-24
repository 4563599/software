package com.demo.threads;

import java.util.*;
import java.util.concurrent.*;

/**
 * T07 sleep 与 wait、notify 与 notifyAll
 * 场景：小明占着试衣间，小红想进来；厨师做菜，两个服务员等着端。
 * 看什么：sleep 时小红进不来，wait 时可以；notify 叫错了人，大家都等下去，notifyAll 就没事。
 */
public class T07_SleepWaitNotify {

    public static void main(String[] args) throws Exception {
        String.format("%4d", 1);                // 先热身，免得第一行的时间不准
        begin("sleep：锁着门，在试衣间里睡觉");
        tryRoom(T07_SleepWaitNotify::sleepInside);
        begin("wait：走出来在旁边等，别人可以先用");
        tryRoom(T07_SleepWaitNotify::waitOutside);
        begin("wait 没写在 synchronized 里（错误）");
        try { lock.wait(); } catch (IllegalMonitorStateException e) { System.out.println("  × 报错 " + e.getClass().getSimpleName()); }

        begin("notify：只叫醒一个（错误）");
        serveDishes(new WrongTable());
        begin("notifyAll：全部叫醒");
        serveDishes(new Table());
    }

    // ---------- sleep 与 wait：小明占着试衣间 ----------

    static final Object lock = new Object();    // 试衣间的钥匙

    static void sleepInside() throws InterruptedException {
        synchronized (lock) {
            say("小明进了试衣间，sleep(500)");
            Thread.sleep(500);                  // 关键：不放锁，这段时间别人进不来
            say("小明醒了，出来");
        }
    }

    static void waitOutside() throws InterruptedException {
        synchronized (lock) {
            say("小明进了试衣间，wait()");
            lock.wait();                        // 关键：放开锁，在旁边等别人叫
            say("小明被叫醒，又拿到了锁，接着试");
        }
    }

    static void useRoom() throws InterruptedException {
        synchronized (lock) {
            say("小红进了试衣间");
            Thread.sleep(100);
            say("小红用完了，叫一声小明");
            lock.notifyAll();                   // 叫醒了也要等小红放开锁，小明才能往下走
        }
    }

    static void tryRoom(Step ming) throws InterruptedException {
        Thread first = start("小明", ming);
        Thread.sleep(50);                       // 小红晚来 50 毫秒
        Thread second = start("小红", T07_SleepWaitNotify::useRoom);
        first.join();
        second.join();
    }

    // ---------- notify 与 notifyAll：一个厨师，两个服务员 ----------

    static class Table {
        private final Queue<String> dishes = new LinkedList<>();

        synchronized void put(String dish) throws InterruptedException {
            while (dishes.size() == 1) wait();  // 台子只放得下 1 份，满了就等
            dishes.offer(dish);
            say("厨师放上 " + dish);
            wake();
        }

        synchronized String take() throws InterruptedException {
            while (dishes.isEmpty()) {          // 关键：用 while，不要用 if，醒来要再看一眼
                wait();                         // 等的时候会放开锁
                if (dishes.isEmpty()) say(name() + "被叫醒：台子是空的，接着等");
            }
            String dish = dishes.poll();
            say(name() + "端走 " + dish);
            wake();
            return dish;
        }

        void wake() { notifyAll(); }            // 关键：全部叫醒，各自再看一眼
    }

    /** 错误：只叫醒一个，可能叫错人 */
    static class WrongTable extends Table {
        @Override
        void wake() { notify(); }
    }

    static void serveDishes(Table table) throws InterruptedException {
        CountDownLatch served = new CountDownLatch(2);
        List<Thread> people = new ArrayList<>();
        for (int i = 1; i <= 2; i++) {
            Thread waiter = start("服务员" + i, () -> { table.take(); served.countDown(); });
            while (waiter.getState() != Thread.State.WAITING) Thread.sleep(1);     // 等他排上队，再叫下一个
            people.add(waiter);
        }
        people.add(start("厨师", () -> {
            synchronized (table) { table.put("菜1"); table.put("菜2"); }            // 连着放两份，第二份放不下，就等着
        }));
        boolean all = served.await(1, TimeUnit.SECONDS);
        System.out.println(all ? "  √ 2 份都端走了" : "  × 等了 1 秒，还有 " + served.getCount() + " 份没端走，厨师和服务员都在等");
        for (Thread person : people) person.interrupt();
    }

    // ---------- 开线程和打印 ----------

    interface Step { void run() throws InterruptedException; }

    static Thread start(String name, Step step) {
        Thread thread = new Thread(() -> { try { step.run(); } catch (InterruptedException ignored) { } }, name);
        thread.start();
        return thread;
    }

    static String name() { return Thread.currentThread().getName(); }

    static long start;

    static void begin(String title) {
        System.out.println((start == 0 ? "" : "\n") + "== " + title + " ==");
        start = System.currentTimeMillis();
    }

    static synchronized void say(String text) { System.out.printf("  %4d 毫秒  %s%n", System.currentTimeMillis() - start, text); }
}
