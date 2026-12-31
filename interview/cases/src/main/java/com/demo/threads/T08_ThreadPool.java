package com.demo.threads;

import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * T08 线程池
 * 场景：餐厅有 2 个正式工、3 个等位的座位、最多再叫 2 个临时工，来了 8 桌客人。
 * 看什么：客人依次交给谁，第 8 桌被拒绝；四种拒绝策略各怎么做；和每次都新建线程比快多少。
 */
public class T08_ThreadPool {

    public static void main(String[] args) throws Exception {
        // 先热身，免得第一行的时间不准
        String.format("%4d", 1);
        // ① 来 8 桌，看每一桌交给了谁
        openRestaurant();
        System.out.println("\n== 四种拒绝策略：1 个员工、1 个座位，来 3 桌 ==");
        // ② 位置都满了，四种处理办法各试一次
        fullHouse("AbortPolicy", new ThreadPoolExecutor.AbortPolicy());
        fullHouse("CallerRunsPolicy", new ThreadPoolExecutor.CallerRunsPolicy());
        fullHouse("DiscardPolicy", new ThreadPoolExecutor.DiscardPolicy());
        fullHouse("DiscardOldestPolicy", new ThreadPoolExecutor.DiscardOldestPolicy());
        // ③ 为什么要用池子：比一比用时
        compareSpeed();
    }

    // ---------- 8 桌客人依次交给谁 ----------

    static final AtomicInteger number = new AtomicInteger();

    static ThreadPoolExecutor createPool() {
        return new ThreadPoolExecutor(
                // 核心线程：2 个正式工，一直在
                2,
                // 最大线程：2 个正式工 + 2 个临时工
                4,
                // 临时工闲 1 秒就走
                1, TimeUnit.SECONDS,
                // 关键：等位的座位，最多 3 桌，一定要有上限
                new ArrayBlockingQueue<>(3),
                // 招人，给他起个名字
                task -> new Thread(task, "员工" + number.incrementAndGet()),
                // 人和座位都满了怎么办：报错
                new ThreadPoolExecutor.AbortPolicy());
    }

    static void openRestaurant() throws InterruptedException {
        System.out.println("== 2 个正式工、3 个座位、最多 4 个人，来 8 桌 ==");
        ThreadPoolExecutor pool = createPool();
        start = System.currentTimeMillis();
        for (int i = 1; i <= 8; i++) {
            String table = "第 " + i + " 桌";
            int before = pool.getPoolSize();
            try {
                // 把任务交给线程池
                // 关键：把任务交给线程池，由它安排谁来做
                pool.execute(() -> serve(table));
                boolean hired = pool.getPoolSize() > before;
                say("来了" + table + " → " + (!hired ? "先坐着等（等位 " + pool.getQueue().size() + " 桌）" : before < 2 ? "招一个正式工" : "座位满了，招一个临时工"));
            } catch (RejectedExecutionException e) {
                say("来了" + table + " → 人和座位都满了，拒绝");
            }
            pause(5);
        }
        pause(2200);
        System.out.println("  忙完过一会儿，还剩 " + pool.getPoolSize() + " 个员工，临时工走了");
        pool.shutdown();
    }

    static void serve(String table) {
        say("    " + table + "，由 " + Thread.currentThread().getName() + " 服务");
        pause(300);
    }

    // ---------- 四种拒绝策略 ----------

    static void fullHouse(String name, RejectedExecutionHandler policy) throws InterruptedException {
        ThreadPoolExecutor pool = new ThreadPoolExecutor(1, 1, 0, TimeUnit.SECONDS, new ArrayBlockingQueue<>(1), policy);
        Thread boss = Thread.currentThread();
        List<String> served = new CopyOnWriteArrayList<>();
        String error = "";
        for (int i = 1; i <= 3; i++) {
            String table = "第" + i + "桌";
            try {
                pool.execute(() -> {
                    served.add(table + (Thread.currentThread() == boss ? "（老板自己做）" : ""));
                    pause(100);
                });
            } catch (RejectedExecutionException e) {
                error = "；" + table + "报错";
            }
            pause(20);
        }
        pool.shutdown();
        pool.awaitTermination(2, TimeUnit.SECONDS);
        System.out.println("  " + name + "：做了 " + String.join("、", served) + error);
    }

    // ---------- 为什么要用线程池 ----------

    static void compareSpeed() throws InterruptedException {
        System.out.println("\n== 做 5000 个小任务 ==");
        CountDownLatch one = new CountDownLatch(5000), two = new CountDownLatch(5000);
        long begin = System.nanoTime();
        // 错：每个任务都新建一个线程
        for (int i = 0; i < 5000; i++) new Thread(one::countDown).start();
        one.await();
        System.out.printf("  × 每次新建线程：%.0f 毫秒%n", (System.nanoTime() - begin) / 1e6);
        ExecutorService pool = Executors.newFixedThreadPool(4);
        begin = System.nanoTime();
        // 对：5000 个任务，4 个线程轮流做
        for (int i = 0; i < 5000; i++) pool.execute(two::countDown);
        two.await();
        System.out.printf("  √ 4 个线程反复用：%.0f 毫秒%n", (System.nanoTime() - begin) / 1e6);
        pool.shutdown();
    }

    // ---------- 打印和等待 ----------

    static long start;

    static synchronized void say(String text) { System.out.printf("  %4d 毫秒  %s%n", System.currentTimeMillis() - start, text); }

    static void pause(int time) {
        try { Thread.sleep(time); } catch (InterruptedException e) { Thread.currentThread().interrupt(); }
    }
}
