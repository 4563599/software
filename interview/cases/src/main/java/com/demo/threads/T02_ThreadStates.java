package com.demo.threads;

import java.io.*;
import java.net.*;
import java.util.concurrent.*;

/**
 * T02 线程的状态、阻塞的原因
 * 场景：看着一个线程从出生到结束；再让六个线程因为不同的原因停下来。
 * 看什么：每一步都打印出线程当时的真实状态；等对方发数据时，状态显示的是 RUNNABLE；interrupt() 能叫醒谁。
 */
public class T02_ThreadStates {
    static final Object lock = new Object();

    public static void main(String[] args) throws Exception {
        // ① 看一个线程从头走到尾，六种状态都经过一次
        oneLife();
        // ② 看六个线程，各自为什么停下来
        whyStopped();
    }

    // ---------- 一个线程的六种状态 ----------

    static void work() {
        // 锁在别人手里，就停在这里：BLOCKED
        synchronized (lock) {
            try {
                // 定了闹钟，到点自己醒：TIMED_WAITING
                Thread.sleep(400);
                // 没有闹钟，等别人叫：WAITING
                lock.wait();
            } catch (InterruptedException ignored) { }
        }
        long end = System.nanoTime() + 300_000_000L;
        // 正在算，或排队等 CPU：RUNNABLE
        while (System.nanoTime() < end) { }
    }

    static void oneLife() throws InterruptedException {
        System.out.println("== 一个线程的一生 ==");
        Thread t = new Thread(T02_ThreadStates::work);
        show(t, "new 出来，还没 start");
        // 主线程先占住锁
        synchronized (lock) {
            t.start();
            Thread.sleep(100);
            show(t, "锁被主线程拿着，在门口排队");
        }
        Thread.sleep(200);
        show(t, "拿到了锁，sleep(400) 休息中");
        Thread.sleep(400);
        show(t, "wait()，一直等别人叫");
        // 关键：不叫它，它会永远等下去
        synchronized (lock) { lock.notifyAll(); }
        Thread.sleep(100);
        show(t, "被叫醒，正在计算");
        t.join();
        show(t, "做完了");
    }

    // ---------- 线程为什么停下来 ----------

    static void whyStopped() throws Exception {
        System.out.println("\n== 六个线程，停下来的原因都不同 ==");
        Object busy = new Object();
        BlockingQueue<String> queue = new ArrayBlockingQueue<>(1);
        ServerSocket server = new ServerSocket(0);
        Socket phone = new Socket("127.0.0.1", server.getLocalPort());
        // 对方连上了，但一直不发数据
        Socket other = server.accept();
        BufferedReader reader = new BufferedReader(new InputStreamReader(phone.getInputStream()));
        // 锁在主线程手里
        synchronized (busy) {
            Thread sleeping = stop("主动睡觉", () -> Thread.sleep(10_000));
            stop("等通知", () -> { synchronized (lock) { lock.wait(); } });
            Thread blocked = stop("等锁", () -> { synchronized (busy) { } });
            stop("等另一个线程做完", () -> sleeping.join());
            stop("队列是空的，等有东西", () -> queue.take());
            // 关键：明明卡着，却显示 RUNNABLE
            stop("对方没发数据，等数据", () -> reader.readLine());

            System.out.println("\n== interrupt() 能叫醒谁 ==");
            // 关键：叫醒两个线程，一个在睡觉，一个在等锁
            sleeping.interrupt();
            blocked.interrupt();
            Thread.sleep(100);
            show(sleeping, "睡觉的：马上醒了，收到 InterruptedException");
            show(blocked, "等锁的：不理它，还在等");
        }
        // 看完了，让它们都结束
        synchronized (lock) { lock.notifyAll(); }
        queue.put("结束");
        phone.close();
        other.close();
        server.close();
    }

    interface Step { void run() throws Exception; }

    /** 开一个线程去做这件事，等它停下来，再看它的状态 */
    static Thread stop(String why, Step step) throws InterruptedException {
        Thread thread = new Thread(() -> { try { step.run(); } catch (Exception ignored) { } });
        thread.setDaemon(true);
        thread.start();
        Thread.sleep(100);
        show(thread, why);
        return thread;
    }

    static void show(Thread thread, String text) { System.out.printf("  %-14s %s%n", thread.getState(), text); }
}
