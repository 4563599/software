package com.demo.threads;

import java.util.concurrent.CountDownLatch;
import java.util.concurrent.atomic.*;
import java.util.concurrent.locks.*;

/**
 * T10 Atomic、悲观锁与乐观锁、几种常见的锁
 * 场景：直播间点赞，很多人同时加一；两个人同时改库存；钱被取走又存回来；很多人一起看商品信息。
 * 看什么：悲观锁、乐观锁都能加对，谁更快；乐观锁怎么发现别人改过；可重入锁、公平锁、读写锁各有什么特点。
 */
public class T10_AtomicAndLocks {

    public static void main(String[] args) throws Exception {
        // ① 点赞：同样加 160 万次，五种写法比一比
        likeTogether();
        // ② 版本号：两个人同时改库存
        changeStock();
        // ③ ABA：变过又变回来，能不能发现
        changeMoney();
        System.out.println("\n== 可重入锁：拿着锁，还能再进一次 ==");
        // ④ 可重入：拿着锁再进一次
        a();
        // ⑤ 公平不公平：看用锁的顺序
        waitInLine();
        // ⑥ 读写锁：看的人能不能一起看
        readTogether();
    }

    // ---------- 直播间点赞：八个线程各点 20 万次 ----------

    interface Likes { void add(); long get(); }

    /** 错误：count++ 是读、加、写三步，会少加 */
    static class WrongLikes implements Likes {
        private int count;

        public void add() { count++; }

        public long get() { return count; }
    }

    /** 悲观锁：先锁上再改，别人排队 */
    static class LockLikes implements Likes {
        private int count;

        public synchronized void add() { count++; }

        public long get() { return count; }
    }

    /** 乐观锁：不锁，改的时候看一眼有没有变 */
    static class CasLikes implements Likes {
        private final AtomicInteger count = new AtomicInteger();
        private final LongAdder again = new LongAdder();

        public void add() {
            while (true) {
                // 我刚才看到的数
                int old = count.get();
                // 关键：还是 old，才改成 old + 1
                if (count.compareAndSet(old, old + 1)) return;
                // 被别人抢先了，转一圈再来（自旋）
                again.increment();
            }
        }

        public long get() { return count.get(); }
    }

    /** 现成的写法，意思和 CasLikes 一样 */
    static class AtomicLikes implements Likes {
        private final AtomicInteger count = new AtomicInteger();

        public void add() { count.incrementAndGet(); }

        public long get() { return count.get(); }
    }

    /** 抢的人多时更快：分成几份各加各的，最后加起来 */
    static class AdderLikes implements Likes {
        private final LongAdder count = new LongAdder();

        public void add() { count.increment(); }

        public long get() { return count.sum(); }
    }

    static void likeTogether() throws InterruptedException {
        System.out.println("== 八个线程各点赞 20 万次，应该是 1600000 ==");
        test("不处理", new WrongLikes());
        test("悲观锁 synchronized", new LockLikes());
        CasLikes cas = new CasLikes();
        test("乐观锁 自己写", cas);
        System.out.println("      其中有 " + cas.again + " 次被别人抢先，重新来过");
        test("乐观锁 AtomicInteger", new AtomicLikes());
        test("LongAdder", new AdderLikes());
    }

    static void test(String name, Likes likes) throws InterruptedException {
        // 关键：八个线程同时调 add()，每个调 20 万次
        double time = time(8, () -> { for (int i = 0; i < 200_000; i++) likes.add(); });
        System.out.printf("  %s %s：%d，%.0f 毫秒%n", likes.get() == 1_600_000 ? "√" : "×", name, likes.get(), time);
    }

    // ---------- 版本号：两个人同时改库存 ----------

    static class Goods {
        private int stock = 10, version = 5;

        /** 版本没变才改，返回改了几行，和数据库的 UPDATE 一样 */
        synchronized int update(int seenVersion) {
            // 被别人抢先改了
            if (version != seenVersion) return 0;
            stock--;
            version++;
            return 1;
        }
    }

    static void changeStock() {
        System.out.println("\n== 版本号：小明和小红都看到 version = 5 ==");
        Goods goods = new Goods();
        int ming = goods.version, hong = goods.version;
        // 小明先改，版本还是 5，改成功
        System.out.println("  小明改库存：改了 " + goods.update(ming) + " 行，库存 " + goods.stock);
        System.out.println("  小红改库存：改了 " + goods.update(hong) + " 行，被小明抢先了");
        // 重新看一眼，再来一次
        hong = goods.version;
        System.out.println("  小红再来一次：改了 " + goods.update(hong) + " 行，库存 " + goods.stock);
    }

    // ---------- ABA：钱被取走，又存回来 ----------

    static void changeMoney() {
        System.out.println("\n== ABA：100 元被取走，又存回来 ==");
        AtomicReference<String> money = new AtomicReference<>("100 元");
        String seen = money.get();
        money.set("0 元");
        // 中间变过，又变回来了
        money.set("100 元");
        boolean changed = money.compareAndSet(seen, "50 元");
        System.out.println("  × 普通 CAS：" + (changed ? "改成功了，没发现中间变过" : "没改成"));

        AtomicStampedReference<String> stamped = new AtomicStampedReference<>("100 元", 1);
        // 关键：连版本号一起记下来
        int version = stamped.getStamp();
        stamped.set("0 元", 2);
        stamped.set("100 元", 3);
        changed = stamped.compareAndSet("100 元", "50 元", version, version + 1);
        System.out.println("  √ 带版本号：" + (changed ? "改成功了" : "没改成，版本从 1 变成了 " + stamped.getStamp() + "，发现变过"));
    }

    // ---------- 可重入锁 ----------

    static synchronized void a() {
        System.out.println("  a() 拿到了锁，再调 b()");
        // 关键：b() 要的是同一把锁，自己拿着，可以直接进
        b();
    }

    static synchronized void b() { System.out.println("  √ b() 也进来了，没有把自己锁死"); }

    // ---------- 公平锁与非公平锁 ----------

    static void waitInLine() throws InterruptedException {
        System.out.println("\n== 公平锁：三个人轮流用，每人用 3 次 ==");
        System.out.println("  默认（非公平）：" + useThreeTimes(new ReentrantLock()) + " ← 刚用完的人又插队");
        System.out.println("  公平：          " + useThreeTimes(new ReentrantLock(true)) + " ← 先来先得");
    }

    static String useThreeTimes(ReentrantLock lock) throws InterruptedException {
        StringBuffer order = new StringBuffer();
        Thread[] people = new Thread[3];
        for (int i = 0; i < 3; i++) {
            String name = "甲乙丙".substring(i, i + 1);
            people[i] = new Thread(() -> {
                for (int n = 0; n < 3; n++) {
                    lock.lock();
                    try { order.append(name); pause(20); } finally { lock.unlock(); }
                }
            });
            people[i].start();
            // 按甲、乙、丙的顺序来
            pause(5);
        }
        for (Thread person : people) person.join();
        return order.toString();
    }

    // ---------- 读写锁：读可以一起，写要独占 ----------

    static class Cache {
        private final ReadWriteLock lock = new ReentrantReadWriteLock();
        private String value = "旧价格";

        String read() {
            // 关键：大家可以一起读
            lock.readLock().lock();
            try { pause(10); return value; } finally { lock.readLock().unlock(); }
        }

        void write(String newValue) {
            // 写的时候，读和写都要等
            lock.writeLock().lock();
            try { pause(10); value = newValue; } finally { lock.writeLock().unlock(); }
        }
    }

    /** 对比：读也要排队 */
    static class SlowCache {
        private final String value = "旧价格";

        synchronized String read() { pause(10); return value; }
    }

    static void readTogether() throws InterruptedException {
        System.out.println("\n== 读写锁：八个人同时看，每人看 5 次，每次 10 毫秒 ==");
        SlowCache slow = new SlowCache();
        System.out.printf("  × 普通锁：%.0f 毫秒，一个个排队看%n", time(8, () -> { for (int i = 0; i < 5; i++) slow.read(); }));
        Cache cache = new Cache();
        System.out.printf("  √ 读写锁：%.0f 毫秒，大家一起看%n", time(8, () -> { for (int i = 0; i < 5; i++) cache.read(); }));
        cache.write("新价格");
        System.out.println("  改完再看：" + cache.read());
    }

    // ---------- 开线程和等待 ----------

    /** 几个线程做同一件事：人到齐了一起开始，返回一共用了多少毫秒 */
    static double time(int count, Runnable work) throws InterruptedException {
        CountDownLatch ready = new CountDownLatch(count);
        Thread[] threads = new Thread[count];
        for (int i = 0; i < count; i++) {
            threads[i] = new Thread(() -> {
                ready.countDown();
                while (ready.getCount() > 0) Thread.yield();
                work.run();
            });
            threads[i].start();
        }
        ready.await();
        long start = System.nanoTime();
        for (Thread thread : threads) thread.join();
        return (System.nanoTime() - start) / 1e6;
    }

    static void pause(int time) {
        try { Thread.sleep(time); } catch (InterruptedException e) { Thread.currentThread().interrupt(); }
    }
}
