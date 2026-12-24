package com.demo.threads;

import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.locks.*;

/**
 * T09 BlockingQueue
 * 场景：厨师做包子快，服务员端得慢，中间的台子最多放 3 个。
 * 看什么：台子满了厨师自动停下，空了服务员自动等；再自己写一个，只要一把锁和两个等待条件；最后看四种放法、四种取法有什么不同。
 */
public class T09_BlockingQueue {

    public static void main(String[] args) throws Exception {
        String.format("%4d", 1);                // 先热身，免得第一行的时间不准
        busyKitchen();
        ownQueue();
        fourWays();
    }

    // ---------- 厨师做得快，服务员端得慢 ----------

    /** 厨师：50 毫秒做一个 */
    static void cook(BlockingQueue<String> table) throws InterruptedException {
        for (int i = 1; i <= 7; i++) {
            Thread.sleep(50);
            if (table.remainingCapacity() == 0) say("厨师：满了，等位置", table);
            table.put("包子" + i);              // 关键：满了就停在这一行，有空位自动继续
            say("厨师放上 包子" + i, table);
        }
    }

    /** 服务员：150 毫秒端一个 */
    static void serve(BlockingQueue<String> table) throws InterruptedException {
        for (int i = 1; i <= 7; i++) {
            if (table.isEmpty()) say("服务员：空的，等包子", table);
            String food = table.take();         // 关键：空了就停在这一行，有东西自动继续
            say("服务员端走 " + food, table);
            Thread.sleep(150);
        }
    }

    static void busyKitchen() throws InterruptedException {
        begin("做得快，端得慢");
        BlockingQueue<String> table = new ArrayBlockingQueue<>(3);      // 台子最多放 3 个
        Thread waiter = start(() -> serve(table));
        Thread cook = start(() -> cook(table));
        cook.join();
        waiter.join();
    }

    // ---------- 自己写一个：一把锁 + 两个等待条件 ----------

    static class MyQueue {
        private final Queue<String> items = new LinkedList<>();
        private final int capacity;
        private final ReentrantLock lock = new ReentrantLock();
        private final Condition notFull = lock.newCondition();      // 放的人在这里等
        private final Condition notEmpty = lock.newCondition();     // 取的人在这里等

        MyQueue(int capacity) { this.capacity = capacity; }

        void put(String item) throws InterruptedException {
            lock.lockInterruptibly();
            try {
                while (items.size() == capacity) notFull.await();   // 满了，等“不满”
                items.offer(item);
                notEmpty.signal();                                  // 告诉取的人：有东西了
            } finally {
                lock.unlock();
            }
        }

        String take() throws InterruptedException {
            lock.lockInterruptibly();
            try {
                while (items.isEmpty()) notEmpty.await();           // 空了，等“不空”
                String item = items.poll();
                notFull.signal();                                   // 告诉放的人：有空位了
                return item;
            } finally {
                lock.unlock();
            }
        }
    }

    static void ownQueue() throws InterruptedException {
        begin("自己写的队列，最多放 2 个");
        MyQueue table = new MyQueue(2);
        Thread cook = start(() -> {
            for (int i = 1; i <= 4; i++) { table.put("包子" + i); say("厨师放上 包子" + i); }
        });
        for (int i = 1; i <= 4; i++) { Thread.sleep(100); say("服务员端走 " + table.take()); }
        cook.join();
    }

    // ---------- 四种放法、四种取法 ----------

    static void fourWays() throws InterruptedException {
        begin("满了以后，四种放法");
        BlockingQueue<String> table = new ArrayBlockingQueue<>(1);
        table.put("包子1");
        try { table.add("包子2"); } catch (IllegalStateException e) { say("add：报错 " + e.getMessage()); }
        say("offer：返回 " + table.offer("包子2"));
        say("offer 等 200 毫秒：返回 " + table.offer("包子2", 200, TimeUnit.MILLISECONDS));
        Thread waiter = start(() -> { Thread.sleep(300); table.take(); });      // 300 毫秒后才有人端走
        table.put("包子2");
        say("put：一直等，等到有空位才放进去");
        waiter.join();

        begin("空了以后，四种取法");
        table.clear();
        try { table.remove(); } catch (NoSuchElementException e) { say("remove：报错 " + e.getClass().getSimpleName()); }
        say("poll：返回 " + table.poll());
        say("poll 等 200 毫秒：返回 " + table.poll(200, TimeUnit.MILLISECONDS));
        Thread cook = start(() -> { Thread.sleep(300); table.put("包子3"); });  // 300 毫秒后才做好
        say("take：一直等，等到了 " + table.take());
        cook.join();
    }

    // ---------- 开线程和打印 ----------

    interface Step { void run() throws InterruptedException; }

    static Thread start(Step step) {
        Thread thread = new Thread(() -> { try { step.run(); } catch (InterruptedException ignored) { } });
        thread.start();
        return thread;
    }

    static long start;

    static void begin(String title) {
        System.out.println((start == 0 ? "" : "\n") + "== " + title + " ==");
        start = System.currentTimeMillis();
    }

    static synchronized void say(String text) { System.out.printf("  %4d 毫秒  %s%n", System.currentTimeMillis() - start, text); }

    /** 顺便画出台子：● 是包子，○ 是空位 */
    static synchronized void say(String text, BlockingQueue<?> table) {
        StringBuilder picture = new StringBuilder();
        int count = table.size();
        for (int i = 0; i < 3; i++) picture.append(i < count ? "●" : "○");
        System.out.printf("  %4d 毫秒  [%s]  %s%n", System.currentTimeMillis() - start, picture, text);
    }
}
