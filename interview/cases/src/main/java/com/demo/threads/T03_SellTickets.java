package com.demo.threads;

import java.util.Map;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.locks.ReentrantLock;
import java.util.function.Supplier;

/**
 * T03 多线程同步、怎样保证线程安全
 * 场景：三个窗口卖 100 张票；三个窗口记账；改价格；八个线程一起加载配置。
 * 看什么：不加锁、用两把不同的锁都会超卖，synchronized、ReentrantLock、AtomicInteger 都正好；不共享、不修改、一步完成也能保证安全。
 */
public class T03_SellTickets {

    public static void main(String[] args) throws Exception {
        System.out.println("== 三个窗口卖 100 张票，重复 50 天 ==");
        // ① 同一个 test()，换五种窗口来卖
        test("不加锁", WrongTicketOffice::new);
        test("synchronized", SyncOffice::new);
        test("ReentrantLock", LockOffice::new);
        test("AtomicInteger", AtomicOffice::new);
        test("用两把不同的锁", WrongTwoLocksOffice::new);
        // ② 不共享：各记各的账
        keepOwnCount();
        // ③ 不修改：换一个新的价格
        replacePrice();
        // ④ 一步完成：配置只读一次
        loadConfig();
    }

    // ---------- 三个窗口卖票：四种写法 ----------

    interface Office { boolean sell(); }

    /** 错误：先看、再卖，中间会被别的窗口插进来 */
    static class WrongTicketOffice implements Office {
        private int tickets = 100;

        @Override
        public boolean sell() {
            if (tickets <= 0) return false;
            // 刚看完还有票，就轮到别的窗口了
            Thread.yield();
            tickets--;
            return true;
        }
    }

    /** 办法 1：synchronized，出错也会自动放锁 */
    static class SyncOffice implements Office {
        private int tickets = 100;

        @Override
        // 关键：“看”和“卖”放进同一把锁
        public synchronized boolean sell() {
            if (tickets <= 0) return false;
            Thread.yield();
            tickets--;
            return true;
        }
    }

    /** 办法 2：ReentrantLock，要自己放锁 */
    static class LockOffice implements Office {
        private int tickets = 100;
        private final ReentrantLock lock = new ReentrantLock();

        @Override
        public boolean sell() {
            lock.lock();
            try {
                if (tickets <= 0) return false;
                Thread.yield();
                tickets--;
                return true;
            } finally {
                // 关键：写在 finally，不然出错就永远锁住了
                lock.unlock();
            }
        }
    }

    /** 办法 3：AtomicInteger，不加锁 */
    static class AtomicOffice implements Office {
        private final AtomicInteger tickets = new AtomicInteger(100);

        @Override
        public boolean sell() {
            while (true) {
                int now = tickets.get();
                if (now <= 0) return false;
                Thread.yield();
                // 关键：没人改过才改，改过就重来
                if (tickets.compareAndSet(now, now - 1)) return true;
            }
        }
    }

    /** 错误：窗口 1 用一把锁，别的窗口用另一把，等于没锁 */
    static class WrongTwoLocksOffice extends WrongTicketOffice {
        private final ReentrantLock lock = new ReentrantLock();

        @Override
        public boolean sell() {
            if (Thread.currentThread().getName().equals("窗口1")) {
                synchronized (this) { return super.sell(); }
            }
            lock.lock();
            try { return super.sell(); } finally { lock.unlock(); }
        }
    }

    static void test(String name, Supplier<Office> open) throws InterruptedException {
        int wrong = 0, most = 0;
        for (int day = 0; day < 50; day++) {
            Office office = open.get();
            AtomicInteger sold = new AtomicInteger();
            // 关键：三个窗口同时调 office.sell()，卖出一张就记一张
            together(3, "窗口", () -> { while (office.sell()) sold.incrementAndGet(); });
            if (sold.get() != 100) wrong++;
            most = Math.max(most, sold.get());
        }
        System.out.println("  " + (wrong == 0 ? "√ " : "× ") + name + "：卖错 " + wrong + " 天，最多一天卖出 " + most + " 张");
    }

    // ---------- 不共享：各记各的账 ----------

    static int total;

    /** 错误：三个窗口改同一个数 */
    static void countWrong() {
        for (int i = 0; i < 10_000; i++) {
            int now = total;
            // 刚读完，就轮到别的窗口了
            Thread.yield();
            // 别人刚加的，被这一句盖掉
            total = now + 1;
        }
    }

    static void count(AtomicInteger sum) {
        // 关键：局部变量，别的线程碰不到
        int mine = 0;
        for (int i = 0; i < 10_000; i++) {
            int now = mine;
            Thread.yield();
            mine = now + 1;
        }
        // 最后才加到一起
        sum.addAndGet(mine);
    }

    static void keepOwnCount() throws InterruptedException {
        System.out.println("\n== 不共享：三个窗口各记 1 万笔账 ==");
        together(3, "窗口", T03_SellTickets::countWrong);
        System.out.println("  × 都改同一个数：一共 " + total + " 笔");
        AtomicInteger sum = new AtomicInteger();
        together(3, "窗口", () -> count(sum));
        System.out.println("  √ 各记各的，最后加起来：一共 " + sum + " 笔");
    }

    // ---------- 不修改：换一个新的，不改旧的 ----------

    /** 错误：原价和半价分两步改，改到一半会被别人看到 */
    static class WrongPrice {
        volatile int price = 100, half = 50;

        void change(int newPrice) {
            price = newPrice;
            Thread.yield();
            half = newPrice / 2;
        }
    }

    static final class Price {
        // 关键：final，造好以后谁也改不了
        final int price, half;

        Price(int price) {
            this.price = price;
            this.half = price / 2;
        }
    }

    static volatile Price current = new Price(100);

    static void replacePrice() throws InterruptedException {
        System.out.println("\n== 不修改：一边改价 2 万次，一边看价格 ==");
        WrongPrice wrong = new WrongPrice();
        int bad = watch(i -> wrong.change(i % 2 == 0 ? 100 : 200), () -> wrong.half * 2 == wrong.price);
        System.out.println("  × 改旧的：" + (bad > 0 ? "有 " + bad + " 次，半价和原价对不上" : "这次没看到对不上的，再运行一次试试"));
        bad = watch(i -> current = new Price(i % 2 == 0 ? 100 : 200), () -> {
            // 拿到的这一个，里面的数永远是配好的
            Price seen = current;
            return seen.half * 2 == seen.price;
        });
        System.out.println("  √ 换新的：有 " + bad + " 次对不上");
    }

    interface Change { void to(int i); }

    /** 一个线程改 2 万次，另一个线程一直看，返回有几次改到一半被看到 */
    static int watch(Change change, Supplier<Boolean> right) throws InterruptedException {
        Thread changer = new Thread(() -> { for (int i = 0; i < 20_000; i++) change.to(i); });
        int bad = 0;
        boolean last = true;
        changer.start();
        while (changer.isAlive()) {
            boolean now = right.get();
            // 同一次没改完的，只算一次
            if (!now && last) bad++;
            last = now;
        }
        return bad;
    }

    // ---------- 先查再放，要一步完成 ----------

    static final AtomicInteger created = new AtomicInteger();

    static String create() {
        // 读文件要一点时间
        pause(20);
        return "第 " + created.incrementAndGet() + " 份";
    }

    /** 错误：Map 是线程安全的，可是先查、再放是两步，中间会被别人插进来 */
    static void loadWrong(Map<String, String> map) {
        if (!map.containsKey("配置")) map.put("配置", create());
    }

    static void load(Map<String, String> map) {
        // 关键：查和放一步完成
        map.computeIfAbsent("配置", key -> create());
    }

    static void loadConfig() throws InterruptedException {
        System.out.println("\n== 一步完成：八个线程都要用配置，只该读一次文件 ==");
        Map<String, String> one = new ConcurrentHashMap<>(), two = new ConcurrentHashMap<>();
        // 错：八个线程都去查，都看到“还没有”
        together(8, "线程", () -> loadWrong(one));
        System.out.println("  × 先 containsKey 再 put：读了 " + created.getAndSet(0) + " 次文件");
        // 对：查和放一步完成
        together(8, "线程", () -> load(two));
        System.out.println("  √ computeIfAbsent：读了 " + created + " 次文件");
    }

    // ---------- 开线程和等待 ----------

    /** 开几个线程做同一件事：人到齐了一起开始，再等它们都做完 */
    static void together(int count, String name, Runnable work) throws InterruptedException {
        CountDownLatch ready = new CountDownLatch(count);
        Thread[] threads = new Thread[count];
        for (int i = 0; i < count; i++) {
            threads[i] = new Thread(() -> {
                ready.countDown();
                while (ready.getCount() > 0) Thread.yield();
                work.run();
            }, name + (i + 1));
            threads[i].start();
        }
        for (Thread thread : threads) thread.join();
    }

    static void pause(int time) {
        try { Thread.sleep(time); } catch (InterruptedException e) { Thread.currentThread().interrupt(); }
    }
}
