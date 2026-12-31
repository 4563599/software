package com.demo.patterns;

import java.util.*;

/**
 * D06 原型模式
 * 场景：群发活动短信。模板要查一次服务器（慢），每个人只有名字不同。
 * 看什么：每次重新创建要 5 次；复制模板只要 1 次。
 */
public class D06_Prototype {
    static int loads;

    static class Message implements Cloneable {
        String name = "", text;
        List<String> pictures = new ArrayList<>();

        Message() {
            loads++;
            // 模拟去服务器拿模板
            try { Thread.sleep(100); } catch (InterruptedException ignored) { }
            text = "您有一张充电券";
            pictures.add("活动图");
        }

        @Override protected Message clone() {
            try {
                // 关键：直接抄一份内存，不走构造方法
                Message copy = (Message) super.clone();
                // 里面的列表也要复制，不然会互相影响（案例 J05）
                copy.pictures = new ArrayList<>(pictures);
                return copy;
            } catch (CloneNotSupportedException e) { throw new AssertionError(e); }
        }

        @Override public String toString() { return name + "，" + text + " " + pictures; }
    }

    public static void main(String[] args) {
        String[] people = {"小明", "小红", "小刚", "小丽", "小强"};

        long start = System.currentTimeMillis();
        // ① 每个人都 new 一次，每次都要去拿模板
        for (String name : people) { Message message = new Message(); message.name = name; }
        System.out.println("每次都重新创建：拿了 " + loads + " 次模板，" + (System.currentTimeMillis() - start) + " 毫秒");

        loads = 0;
        start = System.currentTimeMillis();
        // ② 只 new 一次，后面的都照着复制
        Message template = new Message();
        List<Message> all = new ArrayList<>();
        for (String name : people) {
            // 关键：复制一份，再改名字
            Message message = template.clone();
            message.name = name;
            all.add(message);
        }
        System.out.println("复制模板：      拿了 " + loads + " 次模板，" + (System.currentTimeMillis() - start) + " 毫秒\n");

        // ③ 只给小明加一张，看别人有没有跟着多
        all.get(0).pictures.add("VIP 专属图");
        all.forEach(message -> System.out.println("  " + message));
        System.out.println("  只有小明多了一张，说明复制得干净");
        System.out.println("\nAndroid 里的例子：Intent.clone()、Bundle.clone()；Kotlin 用 data class 的 copy()（案例 K05）");
    }
}
