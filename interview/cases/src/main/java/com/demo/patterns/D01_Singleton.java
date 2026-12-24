package com.demo.patterns;

import java.lang.reflect.Constructor;
import java.util.*;
import java.util.concurrent.*;
import java.util.function.Supplier;

/**
 * D01 单例模式
 * 场景：全 App 只能有一个蓝牙管理器，有两个就会互相抢连接。
 * 看什么：20 个线程同时要，简单的懒汉式会造出好几个；其他写法都只有一个；反射能破坏大部分写法。
 */
public class D01_Singleton {
    static void slow() { try { Thread.sleep(2); } catch (InterruptedException ignored) { } }     // 模拟创建比较慢

    static class Lazy {                                     // 错误：两个线程同时看到 null，各造一个
        private static Lazy instance;
        private Lazy() { slow(); }
        static Lazy get() { if (instance == null) instance = new Lazy(); return instance; }
    }

    static class DoubleCheck {
        private static volatile DoubleCheck instance;       // 关键：volatile 防止别人拿到还没造好的
        private DoubleCheck() { slow(); }
        static DoubleCheck get() {
            if (instance == null) {                         // 第一次检查：已经有了就不用排队
                synchronized (DoubleCheck.class) {
                    if (instance == null) instance = new DoubleCheck();     // 第二次检查：排队时别人可能造好了
                }
            }
            return instance;
        }
    }

    static class Holder {                                   // 推荐：用到 Inner 才加载，虚拟机保证只加载一次
        private Holder() { slow(); }
        private static class Inner { static final Holder INSTANCE = new Holder(); }
        static Holder get() { return Inner.INSTANCE; }
    }

    enum One { INSTANCE; One() { slow(); } }                // 最安全：电脑上反射也造不出第二个，手机上不拦

    static int howMany(Supplier<?> get) throws Exception {
        ExecutorService pool = Executors.newFixedThreadPool(20);
        CountDownLatch go = new CountDownLatch(1);
        List<Future<Object>> results = new ArrayList<>();
        for (int i = 0; i < 20; i++) results.add(pool.submit(() -> { go.await(); return get.get(); }));
        go.countDown();                                     // 20 个线程一起冲
        Set<Object> different = Collections.newSetFromMap(new IdentityHashMap<>());
        for (Future<Object> result : results) different.add(result.get());
        pool.shutdown();
        return different.size();
    }

    static String breakIt(Class<?> type, Object old) {
        try {
            Constructor<?> constructor = type.getDeclaredConstructors()[0];
            constructor.setAccessible(true);
            Object another = type.isEnum() ? constructor.newInstance("X", 9) : constructor.newInstance();
            return another == old ? "还是同一个" : "又造出一个，被破坏了";
        } catch (Exception e) { return "造不出来：" + e.getMessage(); }
    }

    public static void main(String[] args) throws Exception {
        System.out.println("== 20 个线程同时要，一共造了几个 ==");
        System.out.println("  普通懒汉式      " + howMany(Lazy::get) + " 个");
        System.out.println("  双重检查        " + howMany(DoubleCheck::get) + " 个");
        System.out.println("  静态内部类      " + howMany(Holder::get) + " 个");
        System.out.println("  枚举            " + howMany(() -> One.INSTANCE) + " 个");

        System.out.println("\n== 用反射再造一个 ==");
        System.out.println("  双重检查        " + breakIt(DoubleCheck.class, DoubleCheck.get()));
        System.out.println("  静态内部类      " + breakIt(Holder.class, Holder.get()));
        System.out.println("  枚举            " + breakIt(One.class, One.INSTANCE));
    }
}
