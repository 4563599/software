package com.demo.threads;

import java.util.concurrent.*;

/**
 * T01 使用多线程的方式、run() 与 start()
 * 场景：查充电桩的状态，每查一个要等 300 毫秒。
 * 看什么：四种方式各在哪个线程里查；调 run() 是一个个查，要 900 毫秒，调 start() 是同时查，只要 300 毫秒。
 */
public class T01_ThreadWays {

    public static void main(String[] args) throws Exception {
        extendThread();
        useRunnable();
        useCallable();
        usePool();
        runWrong();
        startRight();
        startTwice();
    }

    static String query(String sn) {
        pause(300);                             // 等充电桩回话
        System.out.println("  " + sn + " 空闲，在线程 " + Thread.currentThread().getName() + " 里查的");
        return sn + " 空闲";
    }

    // ---------- 方式 1：继承 Thread ----------

    static class QueryThread extends Thread {
        private final String sn;

        QueryThread(String sn) { this.sn = sn; }

        @Override
        public void run() { query(sn); }
    }

    static void extendThread() throws InterruptedException {
        begin("方式 1：继承 Thread");
        Thread thread = new QueryThread("桩1");
        thread.start();
        thread.join();                          // 等它查完
    }

    // ---------- 方式 2：实现 Runnable ----------

    static class QueryTask implements Runnable {
        private final String sn;

        QueryTask(String sn) { this.sn = sn; }

        @Override
        public void run() { query(sn); }
    }

    static void useRunnable() throws InterruptedException {
        begin("方式 2：实现 Runnable，任务和线程分开");
        Thread thread = new Thread(new QueryTask("桩2"), "我的线程");
        thread.start();
        thread.join();
    }

    // ---------- 方式 3：实现 Callable ----------

    static class QueryCall implements Callable<String> {
        private final String sn;

        QueryCall(String sn) { this.sn = sn; }

        @Override
        public String call() { return query(sn); }      // 可以返回结果，也可以抛异常
    }

    static void useCallable() throws Exception {
        begin("方式 3：实现 Callable，能拿到结果");
        FutureTask<String> task = new FutureTask<>(new QueryCall("桩3"));
        new Thread(task).start();
        System.out.println("  结果：" + task.get());      // 会等到查完为止
    }

    // ---------- 方式 4：线程池 ----------

    static void usePool() throws Exception {
        begin("方式 4：线程池，4 个桩只用 2 个线程");
        ExecutorService pool = Executors.newFixedThreadPool(2);
        for (int i = 4; i <= 6; i++) pool.execute(new QueryTask("桩" + i));   // 不要结果
        Future<String> future = pool.submit(new QueryCall("桩7"));           // 要结果
        pool.shutdown();                        // 不再接新任务，做完手里的就下班
        pool.awaitTermination(5, TimeUnit.SECONDS);
        System.out.println("  结果：" + future.get());
    }

    // ---------- run() 与 start() ----------

    /** 错误：调 run() 只是普通的方法调用，还在当前线程里跑 */
    static void runWrong() {
        begin("调 run()（错误）");
        for (int i = 1; i <= 3; i++) new QueryThread("桩" + i).run();
        System.out.println("  × 一个个查，用了 " + used() + " 毫秒");
    }

    static void startRight() throws InterruptedException {
        begin("调 start()");
        Thread[] threads = new Thread[3];
        for (int i = 0; i < 3; i++) {
            threads[i] = new QueryThread("桩" + (i + 1));
            threads[i].start();                 // 关键：start 才会开新线程，不等它做完就往下走
        }
        for (Thread thread : threads) thread.join();
        System.out.println("  √ 同时查，用了 " + used() + " 毫秒");
    }

    static void startTwice() throws InterruptedException {
        begin("同一个线程 start 两次（错误）");
        Thread thread = new QueryThread("桩1");
        thread.start();
        thread.join();
        try {
            thread.start();                     // 做完了也不能再 start，要重新 new 一个
        } catch (IllegalThreadStateException e) {
            System.out.println("  × 报错 " + e.getClass().getSimpleName());
        }
    }

    // ---------- 打印和等待 ----------

    static long start;

    static void begin(String title) {
        System.out.println((start == 0 ? "" : "\n") + "== " + title + " ==");
        start = System.currentTimeMillis();
    }

    static long used() { return System.currentTimeMillis() - start; }

    static void pause(int time) {
        try { Thread.sleep(time); } catch (InterruptedException e) { Thread.currentThread().interrupt(); }
    }
}
