package com.demo.jvm;

/**
 * V04 JVM、Dalvik、ART：解释执行与编译执行
 * 场景：同一段计算，为什么越跑越快；为什么 App 刚装好时打开慢一些。
 * 看什么：前几次慢（一边看一边翻译），后来快好几倍（已经编译成机器码）。
 */
public class V04_InterpreterAndJit {

    // 数一数 3000 以内有多少个质数
    static long work() {
        long count = 0;
        for (int n = 2; n < 3000; n++) {
            boolean prime = true;
            for (int i = 2; i * i <= n; i++) if (n % i == 0) { prime = false; break; }
            if (prime) count++;
        }
        return count;
    }

    public static void main(String[] args) {
        String vm = System.getProperty("java.vm.name") + "，Java " + System.getProperty("java.version"); System.out.println("现在运行在：" + (vm.startsWith("Dalvik") ? "手机的 ART（为了兼容老代码，它还自称 Dalvik）" : vm) + "\n");
        System.out.println("== 同一段代码，反复执行 ==");
        long sum = 0;
        double first = 0;
        for (int round = 1; round <= 20_000; round++) {
            long start = System.nanoTime();
            // ① 同一段代码，反复执行 2 万次
            sum += work();
            double us = (System.nanoTime() - start) / 1000.0;
            if (round == 1) first = us;
            // ② 只挑几次打印，看越跑越快
            if (round == 1 || round == 10 || round == 100 || round == 1000 || round == 20_000)
                System.out.printf("  第 %5d 次 %8.1f 微秒 %s%n", round, us, "█".repeat((int) Math.max(1, Math.min(50, us / first * 50))));
        }
        System.out.println("  越跑越快：虚拟机发现这段代码常用（热点），就在后台把它编译成机器码。结果 " + sum % 1000);

        System.out.println("\n== 三种虚拟机 ==");
        System.out.println("  JVM      电脑上用。执行 .class，靠“栈”传数据，常用代码边跑边编译（JIT）");
        System.out.println("  Dalvik   Android 4.4 及以前。执行 .dex，靠“寄存器”传数据，也是边跑边编译");
        System.out.println("  ART      Android 5.0 起。安装时先编译；7.0 起改成装的时候少编译，边跑边记，充电时再编译常用的");
        System.out.println("  手机上的样子看案例 A44");
    }
}
