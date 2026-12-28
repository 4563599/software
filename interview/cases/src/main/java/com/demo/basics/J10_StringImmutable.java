package com.demo.basics;

import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import java.util.Map;

/**
 * J10 String 不可变、length() 到底数的是什么
 * 场景：用名字做 HashMap 的 key；昵称限制 5 个字，用户输入了表情。
 * 看什么：key 能改就会找不到；一个表情算 2 个长度，直接截断会变成乱码。
 */
public class J10_StringImmutable {

    // 假如字符串能改，大概就是这样
    static class MutableText {
        String value;
        MutableText(String value) { this.value = value; }
        @Override public int hashCode() { return value.hashCode(); }
        @Override public boolean equals(Object other) { return other instanceof MutableText && ((MutableText) other).value.equals(value); }
    }

    static boolean login(MutableText path) {
        // 检查时是安全的
        if (!path.value.equals("/公开")) return false;
        // 别的地方偷偷改了内容
        path.value = "/机密";
        System.out.println("  检查的是 /公开，实际打开的是 " + path.value);
        return true;
    }

    public static void main(String[] args) {
        System.out.println("== 看起来改了，其实是新的一个 ==");
        String a = "abc", b = a;
        // ① a 指向了新的字符串，b 还指着原来的 abc
        a = a + "d";
        System.out.println("  a=" + a + "，b=" + b + "（b 没变，因为 a 指向了新字符串）");

        System.out.println("\n== 好处 1：做 key 不会丢 ==");
        Map<MutableText, String> map = new HashMap<>();
        // ② 用能改的字符串做 key
        MutableText key = new MutableText("小明");
        map.put(key, "13 号桩");
        // 假如 key 能改
        key.value = "小红";
        System.out.println("  能改的 key：改完再找 → " + map.get(key));
        Map<String, String> safe = new HashMap<>();
        // ③ 用 String 做 key
        safe.put("小明", "13 号桩");
        System.out.println("  String 做 key      → " + safe.get("小明"));

        System.out.println("\n== 好处 2：检查过的内容不会被换掉 ==");
        // ④ 检查的时候是“公开”，用的时候已经被换掉了
        login(new MutableText("/公开"));

        System.out.println("\n== 好处 3：相同的内容只存一份 ==");
        // ⑤ 直接写的共用一份，new 出来的是另一份
        System.out.println("  \"abc\" == \"abc\" → " + ("abc" == "abc") + "，new String(\"abc\") == \"abc\" → " + (new String("abc") == "abc")
                + "，intern() 之后 → " + (new String("abc").intern() == "abc"));

        System.out.println("\n== length() 数的是 char 的个数，不是字数 ==");
        System.out.printf("  %-8s length  实际字数  UTF-8 字节%n", "内容");
        for (String[] item : new String[][]{{"abc", "abc"}, {"你好", "你好"}, {"笑脸表情", "\uD83D\uDE00"}, {"a加笑脸", "a\uD83D\uDE00"}}) {
            String text = item[1];
            // ⑥ 同一段文字，三种数法的结果都不一样
            System.out.printf("  %-8s %4d %8d %10d%n", item[0], text.length(), text.codePointCount(0, text.length()), text.getBytes(StandardCharsets.UTF_8).length);
        }
        String nick = "a\uD83D\uDE00";
        // ⑦ 按 length() 截断，会把表情从中间切开
        System.out.println("  把“a加笑脸”截到 2 个长度：" + (Character.isHighSurrogate(nick.substring(0, 2).charAt(1)) ? "表情只剩一半，显示成乱码" : "正常"));
        System.out.println("  正确做法 offsetByCodePoints：保留 " + nick.substring(0, nick.offsetByCodePoints(0, 2)).codePointCount(0, 3) + " 个完整的字");
    }
}
