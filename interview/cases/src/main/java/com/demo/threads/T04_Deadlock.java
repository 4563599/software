package com.demo.threads;

import java.lang.management.*;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.locks.ReentrantLock;

/**
 * T04 死锁
 * 场景：小明转给小红 100 元，同时小红转给小明 30 元，各自锁住自己的账户，等对方的。
 * 看什么：真的死锁，并让 Java 自己报告谁在等谁；再看两种改法都能正常转完。
 */
public class T04_Deadlock {

    public static void main(String[] args) throws Exception {
        System.out.println("== 先锁自己，再锁对方（错误） ==");
        finish(T04_Deadlock::transferWrong);
        ThreadMXBean threads = ManagementFactory.getThreadMXBean();
        long[] ids = threads.findDeadlockedThreads();       // 让 Java 自己找死锁，jstack 用的也是它
        if (ids != null) for (ThreadInfo info : threads.getThreadInfo(ids))
            System.out.println("  发现死锁：「" + info.getThreadName() + "」在等「" + info.getLockOwnerName() + "」手里的锁");

        System.out.println("\n== 办法 1：都先锁 id 小的 ==");
        finish(T04_Deadlock::transfer);

        System.out.println("\n== 办法 2：tryLock，等不到就先放手 ==");
        finish(T04_Deadlock::transferTry);
    }

    static class Account {
        final int id;                           // 每个账户唯一
        final String name;
        final ReentrantLock lock = new ReentrantLock();     // 办法 2 用
        int balance = 1000;

        Account(int id, String name) { this.id = id; this.name = name; }
    }

    // ---------- 错误写法 ----------

    /** 错误：先锁转出方，再锁转入方。两个人互相转，就各拿一把锁等对方 */
    static void transferWrong(Account from, Account to, int amount) {
        synchronized (from) {
            pause(200);                         // 查余额要一点时间
            synchronized (to) {
                from.balance -= amount;
                to.balance += amount;
            }
        }
    }

    // ---------- 办法 1：按同样的顺序加锁 ----------

    static void transfer(Account from, Account to, int amount) {
        // 关键：不管谁转给谁，都先锁 id 小的
        Account first = from.id < to.id ? from : to;
        Account second = first == from ? to : from;
        synchronized (first) {
            pause(200);
            synchronized (second) {
                from.balance -= amount;
                to.balance += amount;
            }
        }
    }

    // ---------- 办法 2：等不到就放手 ----------

    static void transferTry(Account from, Account to, int amount) {
        for (int times = 1; ; times++) {
            if (tryOnce(from, to, amount)) {
                System.out.println("  " + from.name + " 第 " + times + " 次转成功");
                return;
            }
            pause(50);                          // 让开一会儿，再重来
        }
    }

    static boolean tryOnce(Account from, Account to, int amount) {
        from.lock.lock();
        try {
            pause(50);
            if (!to.lock.tryLock(10L * from.id, TimeUnit.MILLISECONDS)) return false;   // 等不到，不等了
            try {
                from.balance -= amount;
                to.balance += amount;
                return true;
            } finally {
                to.lock.unlock();
            }
        } catch (InterruptedException e) {
            return false;
        } finally {
            from.lock.unlock();                 // 关键：没拿到第二把，第一把也放开
        }
    }

    // ---------- 两个人同时转 ----------

    interface Transfer { void run(Account from, Account to, int amount); }

    static void finish(Transfer transfer) throws InterruptedException {
        Account ming = new Account(1, "小明"), hong = new Account(2, "小红");
        Thread one = new Thread(() -> transfer.run(ming, hong, 100), "小明转给小红");
        Thread two = new Thread(() -> transfer.run(hong, ming, 30), "小红转给小明");
        one.setDaemon(true); two.setDaemon(true);           // 死锁的线程永远不会结束，不要拖住整个程序
        one.start(); two.start();
        one.join(1000); two.join(1000);
        boolean done = !one.isAlive() && !two.isAlive();
        System.out.println(done ? "  √ 转完了，小明有 " + ming.balance + " 元，小红有 " + hong.balance + " 元" : "  × 等了 2 秒还没转完");
    }

    static void pause(int time) {
        try { Thread.sleep(time); } catch (InterruptedException e) { Thread.currentThread().interrupt(); }
    }
}
