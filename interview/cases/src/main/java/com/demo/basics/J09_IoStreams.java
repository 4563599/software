package com.demo.basics;

import java.io.*;
import java.nio.channels.FileChannel;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;

/**
 * J09 IO 流
 * 场景：读中文日志、复制一个 8MB 的安装包。
 * 看什么：字节流按字节切会把汉字切坏；加缓冲后快很多。
 */
public class J09_IoStreams {
    public static void main(String[] args) throws Exception {
        Path folder = Files.createTempDirectory("io-case");
        try {
            Path log = folder.resolve("log.txt");
            Files.write(log, "充电完成".getBytes(StandardCharsets.UTF_8));

            System.out.println("== 读中文：字节流 与 字符流 ==");
            // ① 字节流：每次拿 4 个字节，马上转成文字
            try (InputStream in = new FileInputStream(log.toFile())) {
                // 一个汉字 3 个字节，4 个正好切断
                byte[] part = new byte[4];
                StringBuilder text = new StringBuilder();
                for (int n; (n = in.read(part)) > 0; ) text.append(new String(part, 0, n, StandardCharsets.UTF_8));
                System.out.println("  字节流，每 4 个字节转一次：" + text.toString().replace('\uFFFD', '?') + "  ← 汉字被切坏");
            }
            // ② 字符流：每次拿 4 个字
            try (Reader in = new InputStreamReader(new FileInputStream(log.toFile()), StandardCharsets.UTF_8)) {
                // 关键：字符流按“字”读，会自己拼好
                char[] part = new char[4];
                System.out.println("  字符流，每次 4 个字：      " + new String(part, 0, in.read(part)));
            }

            System.out.println("\n== 复制文件的用时 ==");
            Path small = folder.resolve("small.bin"), big = folder.resolve("big.bin"), to = folder.resolve("copy.bin");
            Files.write(small, new byte[100 * 1024]);
            Files.write(big, new byte[8 * 1024 * 1024]);

            long start = System.nanoTime();
            // ③ 没有缓冲，一个字节一个字节地复制
            try (InputStream in = new FileInputStream(small.toFile()); OutputStream out = new FileOutputStream(to.toFile())) {
                // 每个字节都找系统要一次
                for (int b; (b = in.read()) >= 0; ) out.write(b);
            }
            show("100KB 一次读 1 个字节，没有缓冲", start);

            start = System.nanoTime();
            // 关键：外面套一层缓冲
            try (InputStream in = new BufferedInputStream(new FileInputStream(small.toFile()));
                 OutputStream out = new BufferedOutputStream(new FileOutputStream(to.toFile()))) {
                // ④ 循环和 ③ 一模一样，但一次向系统要 8KB
                for (int b; (b = in.read()) >= 0; ) out.write(b);
            }
            show("100KB 一次读 1 个字节，套了缓冲", start);

            start = System.nanoTime();
            try (InputStream in = new FileInputStream(big.toFile()); OutputStream out = new FileOutputStream(to.toFile())) {
                // ⑤ 不套缓冲，自己准备一个 8KB 的数组
                byte[] part = new byte[8192];
                for (int n; (n = in.read(part)) > 0; ) out.write(part, 0, n);
            }
            show("8MB   一次读 8KB", start);

            start = System.nanoTime();
            try (FileChannel in = FileChannel.open(big); FileChannel out = FileChannel.open(to, StandardOpenOption.WRITE, StandardOpenOption.TRUNCATE_EXISTING)) {
                // ⑥ NIO：让系统直接搬，不经过自己的数组
                in.transferTo(0, in.size(), out);
            }
            show("8MB   NIO transferTo", start);
        } finally {
            try (DirectoryStream<Path> files = Files.newDirectoryStream(folder)) { for (Path file : files) Files.delete(file); }
            Files.delete(folder);
        }
    }

    static void show(String name, long start) { System.out.printf("  %s  %8.1f 毫秒%n", name, (System.nanoTime() - start) / 1e6); }
}
