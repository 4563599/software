package com.demo.threads;

import java.util.concurrent.CountDownLatch;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * T05 volatile、synchronized、JMM（Java 内存模型）
 * 场景：点了停止，下载停不停；四个线程一起加数字；八个线程同时要一个单例。
 * 看什么：不加 volatile，下载线程看不到新值；volatile 加不对数，synchronized 才对；单例要两次检查，还要加 volatile。
 */
public class T05_Volatile {

    public static void main(String[] args) throws Exception {
        // ① 可见性：点了停止，下载停不停
        stopDownload();
        // ② 原子性：四个线程一起加
        addNumbers();
        // ③ 有序性：八个线程同时要一个单例
        getSingle();
        System.out.println("\n== JMM 要解决的三个问题 ==");
        System.out.println("  问题      意思                  volatile   synchronized");
        System.out.println("  可见性    改了，别人看得见        √          √");
        System.out.println("  原子性    几步要一口气做完        ×          √");
        System.out.println("  有序性    不要被重新排顺序        √          √");
    }

    // ---------- 可见性：点了停止，下载停不停 ----------

    /** 错误：没加 volatile，下载线程可能一直看着旧的 running */
    static class WrongDownloader implements Runnable {
        private boolean running = true;
        private long blocks;

        @Override
        public void run() {
            // 下载一小块
            while (running) blocks++;
        }

        void stop() { running = false; }
    }

    static class Downloader implements Runnable {
        // 关键：一个线程改了，别的线程马上看得到
        private volatile boolean running = true;
        private long blocks;

        @Override
        public void run() {
            // 下载一小块
            while (running) blocks++;
        }

        void stop() { running = false; }
    }

    static void stopDownload() throws InterruptedException {
        System.out.println("== 可见性：点了停止，下载停不停 ==");
        WrongDownloader wrong = new WrongDownloader();
        // 只差 volatile 一个词，用同样的办法去停
        double time = stopTime(wrong, wrong::stop);
        System.out.println("  × 没加 volatile：" + (time < 0 ? "点了停止，等了 1 秒还在下载" : "这次停了，但 Java 不保证每次都能停"));
        Downloader downloader = new Downloader();
        System.out.printf("  √ volatile：点了停止，%.2f 毫秒后停了%n", stopTime(downloader, downloader::stop));
    }

    /** 点停止之后，过了多少毫秒才停；1 秒还没停就返回 -1 */
    static double stopTime(Runnable download, Runnable stop) throws InterruptedException {
        Thread thread = new Thread(download);
        // 停不下来的，不要拖住整个程序
        thread.setDaemon(true);
        thread.start();
        pause(500);
        long begin = System.nanoTime();
        stop.run();
        thread.join(1000);
        return thread.isAlive() ? -1 : (System.nanoTime() - begin) / 1e6;
    }

    // ---------- 原子性：四个线程各加 5 万次 ----------

    /** 错误：volatile 管不了 count++，它是读、加、写三步 */
    static class WrongCounter {
        private volatile int count;

        void add() { count++; }
    }

    static class Counter {
        private int count;

        // 关键：三步做完，才放下一个线程进来
        synchronized void add() { count++; }
    }

    static void addNumbers() throws InterruptedException {
        System.out.println("\n== 原子性：四个线程各加 5 万次，应该是 200000 ==");
        WrongCounter wrong = new WrongCounter();
        // 错：四个线程一起调 wrong.add()，会少
        together(4, () -> { for (int i = 0; i < 50_000; i++) wrong.add(); });
        System.out.println("  × volatile：" + wrong.count);
        Counter counter = new Counter();
        // 对：四个线程一起调 counter.add()，不会少
        together(4, () -> { for (int i = 0; i < 50_000; i++) counter.add(); });
        System.out.println("  √ synchronized：" + counter.count);
    }

    // ---------- 有序性：双重检查单例 ----------

    /** 错误：先看、再建，几个线程会各建一个 */
    static class WrongSingle {
        static final AtomicInteger created = new AtomicInteger();
        private static WrongSingle instance;

        private WrongSingle() { pause(50); created.incrementAndGet(); }

        static WrongSingle get() {
            if (instance == null) instance = new WrongSingle();
            return instance;
        }
    }

    static class Single {
        static final AtomicInteger created = new AtomicInteger();
        // 关键：不加 volatile，别人可能拿到还没准备好的对象
        private static volatile Single instance;

        private Single() { pause(50); created.incrementAndGet(); }

        static Single get() {
            // 第一次检查：已经有了，就不用排队
            if (instance == null) {
                synchronized (Single.class) {
                    // 第二次检查：排队时别人可能建好了
                    if (instance == null) instance = new Single();
                }
            }
            return instance;
        }
    }

    static void getSingle() throws InterruptedException {
        System.out.println("\n== 双重检查单例：八个线程同时要，应该只建 1 个 ==");
        // 八个线程同时要，都看到“还没有”
        together(8, WrongSingle::get);
        System.out.println("  × 不加锁：建了 " + WrongSingle.created + " 个");
        together(8, Single::get);
        System.out.println("  √ 双重检查：建了 " + Single.created + " 个");
    }

    // ---------- 开线程和等待 ----------

    /** 开几个线程做同一件事：人到齐了一起开始，再等它们都做完 */
    static void together(int count, Runnable work) throws InterruptedException {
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
        for (Thread thread : threads) thread.join();
    }

    static void pause(int time) {
        try { Thread.sleep(time); } catch (InterruptedException e) { Thread.currentThread().interrupt(); }
    }
}
