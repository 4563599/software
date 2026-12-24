package com.demo.threads;

import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.function.BooleanSupplier;

/**
 * T11 多线程同步的五个场景
 * 场景：三个窗口卖票、停止下载、互相转账、厨师做菜和服务员上菜、三个接口都返回再显示页面。
 * 看什么：每个场景先看错误写法会怎样，再看 synchronized、volatile、固定加锁顺序、wait 和 notifyAll、CountDownLatch 怎么解决。
 */
public class T11_SyncScenes {

    public static void main(String[] args) throws Exception {
        String.format("%4d", 1);                            // 先热身，免得第一行的时间不准
        sellTickets();
        stopDownload();
        transferMoney();
        serveDishes();
        openHomePage();
    }

    // ---------- 场景 1：三个窗口卖票 ----------

    /** 错误：先判断、再修改，中间会被别的窗口插进来 */
    static class WrongTicketOffice {
        private int tickets = 100;

        boolean sell() {
            if (tickets <= 0) return false;     // 只剩 1 张时，三个窗口都能通过判断
            pause(1);                           // 出票要一点时间
            tickets--;
            return true;
        }
    }

    static class TicketOffice {
        private int tickets = 100;

        synchronized boolean sell() {           // 关键：判断和修改放进同一把锁
            if (tickets <= 0) return false;
            pause(1);
            tickets--;
            return true;
        }
    }

    static void sellTickets() throws InterruptedException {
        begin("场景 1：三个窗口卖 100 张票");
        WrongTicketOffice wrong = new WrongTicketOffice();
        int sold = openWindows(wrong::sell);
        System.out.println("  × 没加锁：卖出 " + sold + " 张，剩余 " + wrong.tickets + " 张");
        TicketOffice office = new TicketOffice();           // 三个窗口共用同一个对象，抢的才是同一把锁
        sold = openWindows(office::sell);
        System.out.println("  √ synchronized：卖出 " + sold + " 张，剩余 " + office.tickets + " 张");
    }

    static int openWindows(BooleanSupplier sell) throws InterruptedException {
        AtomicInteger sold = new AtomicInteger();
        Thread[] windows = new Thread[3];
        for (int i = 0; i < 3; i++) {
            windows[i] = new Thread(() -> { while (sell.getAsBoolean()) sold.incrementAndGet(); }, "窗口" + (i + 1));
            windows[i].start();
        }
        for (Thread window : windows) window.join();
        return sold.get();
    }

    // ---------- 场景 2：停止下载 ----------

    /** 错误：没加 volatile，下载线程可能一直看着旧的 running */
    static class WrongDownloader implements Runnable {
        private boolean running = true;
        private long blocks;

        @Override
        public void run() {
            while (running) blocks++;           // 下载一小块
        }

        void stop() { running = false; }
    }

    static class Downloader implements Runnable {
        private volatile boolean running = true;    // 关键：一个线程改了，别的线程马上看得到
        private long blocks;

        @Override
        public void run() {
            while (running) blocks++;           // 下载一小块
        }

        void stop() { running = false; }
    }

    static void stopDownload() throws InterruptedException {
        begin("场景 2：点了停止，下载停不停");
        WrongDownloader wrong = new WrongDownloader();
        System.out.println("  × 没加 volatile：" + (stops(wrong, wrong::stop) ? "这次停了，但 Java 不保证每次都能停" : "点了停止，等了 1 秒还在下载"));
        Downloader downloader = new Downloader();
        System.out.println("  √ volatile：" + (stops(downloader, downloader::stop) ? "点了停止，马上就停" : "没停"));
    }

    static boolean stops(Runnable download, Runnable stop) throws InterruptedException {
        Thread thread = new Thread(download);
        thread.setDaemon(true);                             // 停不下来的，不要拖住整个程序
        thread.start();
        pause(300);
        stop.run();
        thread.join(1000);
        return !thread.isAlive();
    }

    // ---------- 场景 3：两个账户互相转账 ----------

    static class Account {
        private final int id;                   // 每个账户唯一
        private int balance = 1000;

        Account(int id) { this.id = id; }
    }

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

    static void transfer(Account from, Account to, int amount) {
        // 关键：不管谁转给谁，都先锁 id 小的
        Account first = from.id < to.id ? from : to;
        Account second = first == from ? to : from;
        synchronized (first) {
            pause(200);
            synchronized (second) {
                if (from.balance < amount) throw new IllegalStateException("余额不足");
                from.balance -= amount;
                to.balance += amount;
            }
        }
    }

    static void transferMoney() throws InterruptedException {
        begin("场景 3：A 转给 B 100 元，同时 B 转给 A 30 元");
        Account a = new Account(1), b = new Account(2);
        boolean done = together(() -> transferWrong(a, b, 100), () -> transferWrong(b, a, 30));
        System.out.println("  × 先锁转出方：" + (done ? "这次转完了" : "等了 1 秒还没转完，死锁了"));
        Account c = new Account(1), d = new Account(2);
        done = together(() -> transfer(c, d, 100), () -> transfer(d, c, 30));
        System.out.println("  √ 先锁 id 小的：" + (done ? "转完了，A 有 " + c.balance + " 元，B 有 " + d.balance + " 元" : "没转完"));
    }

    /** 两件事同时做，最多等 1 秒，返回做完了没有 */
    static boolean together(Runnable one, Runnable two) throws InterruptedException {
        Thread first = new Thread(one), second = new Thread(two);
        first.setDaemon(true); second.setDaemon(true);      // 死锁的线程永远不会结束，不要拖住整个程序
        first.start(); second.start();
        first.join(1000);
        second.join(first.isAlive() ? 1 : 1000);
        return !first.isAlive() && !second.isAlive();
    }

    // ---------- 场景 4：厨师做菜，服务员上菜 ----------

    static class Table {
        private static final int CAPACITY = 2;  // 台子最多放 2 份
        private final Queue<String> dishes = new LinkedList<>();

        synchronized void put(String dish) throws InterruptedException {
            while (dishes.size() == CAPACITY) { // 关键：用 while，醒来要再看一眼
                say("台子满了，厨师等着");
                wait();                         // 放开锁去等
            }
            dishes.offer(dish);
            say("厨师放上 " + dish);
            notifyAll();                        // 叫醒等着端菜的
        }

        synchronized String take() throws InterruptedException {
            while (dishes.isEmpty()) {
                say("台子空了，服务员等着");
                wait();
            }
            String dish = dishes.poll();
            say("服务员端走 " + dish);
            notifyAll();                        // 叫醒等着放菜的
            return dish;
        }
    }

    static void serveDishes() throws InterruptedException {
        begin("场景 4：厨师做得快，服务员上得慢");
        Table table = new Table();
        Thread cook = new Thread(() -> {
            try {
                for (int i = 1; i <= 5; i++) { pause(40); table.put("菜" + i); }        // 40 毫秒做一份
            } catch (InterruptedException ignored) { }
        });
        Thread waiter = new Thread(() -> {
            try {
                for (int i = 1; i <= 5; i++) { table.take(); pause(150); }              // 150 毫秒上一份
            } catch (InterruptedException ignored) { }
        });
        waiter.start(); cook.start();
        cook.join(); waiter.join();
    }

    // ---------- 场景 5：三个接口都返回后再显示页面 ----------

    static final String[] NAMES = {"用户信息", "订单", "优惠券"};
    static final int[] TIMES = {300, 500, 200};             // 每个接口要多少毫秒
    static volatile boolean orderBroken;

    static String request(int i) {
        pause(TIMES[i]);
        if (orderBroken && i == 1) throw new IllegalStateException("服务器出错");
        return NAMES[i];
    }

    /** 错误：订单出错就跳到 catch，减 1 那一行没有执行 */
    static void loadWrong(int i, List<String> page, CountDownLatch latch) {
        try {
            page.add(request(i));
            latch.countDown();
        } catch (Exception e) {
            say(NAMES[i] + " 失败：" + e.getMessage());
        }
    }

    static void load(int i, List<String> page, CountDownLatch latch) {
        try {
            page.add(request(i));
        } catch (Exception e) {
            say(NAMES[i] + " 失败：" + e.getMessage());
        } finally {
            latch.countDown();                  // 关键：写在 finally，失败了也要减 1
        }
    }

    interface Loader { void load(int i, List<String> page, CountDownLatch latch); }

    static void openHomePage() throws InterruptedException {
        begin("场景 5：不等就显示页面（错误）");
        showPage(T11_SyncScenes::load, false);
        begin("场景 5：等 3 个接口都返回");
        showPage(T11_SyncScenes::load, true);
        orderBroken = true;
        begin("场景 5：订单出错，countDown 没写在 finally 里（错误）");
        showPage(T11_SyncScenes::loadWrong, true);
        begin("场景 5：订单出错，countDown 写在 finally 里");
        showPage(T11_SyncScenes::load, true);
    }

    static void showPage(Loader loader, boolean wait) throws InterruptedException {
        ExecutorService pool = Executors.newFixedThreadPool(3);
        List<String> page = new CopyOnWriteArrayList<>();   // 三个线程一起往里放，要用线程安全的集合
        CountDownLatch latch = new CountDownLatch(3);       // 要等几个，就写几
        for (int i = 0; i < 3; i++) {
            int n = i;
            pool.execute(() -> loader.load(n, page, latch));
        }
        if (wait) {
            boolean all = latch.await(1, TimeUnit.SECONDS); // 关键：停在这里，减到 0 才往下走，最多等 1 秒
            if (!all) say("等满 1 秒，还差 " + latch.getCount() + " 个");
        }
        say("显示页面：" + (page.isEmpty() ? "一片空白" : String.join("、", page)));
        pool.shutdown();
        pool.awaitTermination(1, TimeUnit.SECONDS);
    }

    // ---------- 打印和等待 ----------

    static long start;

    static void begin(String title) {
        System.out.println((start == 0 ? "" : "\n") + "== " + title + " ==");
        start = System.currentTimeMillis();
    }

    static synchronized void say(String text) { System.out.printf("  %4d 毫秒  %s%n", System.currentTimeMillis() - start, text); }

    static void pause(int time) {
        try { Thread.sleep(time); } catch (InterruptedException e) { Thread.currentThread().interrupt(); }
    }
}
