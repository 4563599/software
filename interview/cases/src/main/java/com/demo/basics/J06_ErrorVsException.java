package com.demo.basics;

import java.io.IOException;

/**
 * J06 Error 与 Exception
 * 场景：下载固件。网络断了可以重试（Exception），程序写成无限递归只能改代码（Error）。
 * 看什么：三类问题分别怎么处理；finally 的执行顺序；自动关闭资源。
 */
public class J06_ErrorVsException {
    static int depth;

    // 没有出口的递归
    static void endless() { depth++; endless(); }

    // 受检异常：编译器要求写 throws 或者 try-catch
    static void download(int times) throws IOException {
        if (times < 3) throw new IOException("第 " + times + " 次：网络断开");
        System.out.println("  第 " + times + " 次：下载成功");
    }

    @SuppressWarnings("finally")
    static int whoWins() {
        // 不要这样写：会把 try 里的结果和异常都盖掉
        try { return 1; } finally { return 2; }
    }

    static class Connection implements AutoCloseable {
        Connection() { System.out.println("  连接打开"); }
        void read() { throw new IllegalStateException("读到一半出错"); }
        @Override public void close() { System.out.println("  连接关闭（自动调用，出错也会关）"); }
    }

    public static void main(String[] args) {
        System.out.println("== 受检异常：能预料到，处理掉继续跑 ==");
        for (int i = 1; i <= 3; i++) {
            // ① 前两次断网，接住后重试，第 3 次成功
            try { download(i); } catch (IOException e) { System.out.println("  " + e.getMessage() + "，重试"); }
        }

        System.out.println("\n== 运行时异常：多半是代码写错了，应该改代码 ==");
        // ② 一共 4 个字，却从第 9 个开始取：代码写错了
        try { "SN12".substring(9); } catch (RuntimeException e) { System.out.println("  " + e); }

        System.out.println("\n== Error：程序跑不下去了 ==");
        // ③ 自己一直调自己，直到栈满
        try { endless(); } catch (StackOverflowError e) { System.out.println("  递归了 " + depth + " 层后 " + e.getClass().getSimpleName() + "（这里只是为了演示才接住）"); }
        try { long[] big = new long[Integer.MAX_VALUE - 8]; System.out.println(big.length); }
        catch (OutOfMemoryError e) { System.out.println("  一次要 16GB 内存：" + e.getMessage()); }

        System.out.println("\n== 用完自动关闭 ==");
        // 关键：写在括号里，不用自己写 finally
        try (Connection connection = new Connection()) {
            connection.read();
        } catch (IllegalStateException e) {
            System.out.println("  接住：" + e.getMessage());
        }

        System.out.println("\n== finally 里写 return 的坑 ==");
        // ④ 调用 whoWins()，看最后拿到的是 1 还是 2
        System.out.println("  try 返回 1，finally 返回 2，结果是 " + whoWins());
    }
}
