package com.demo.basics;

import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.LinkedHashMap;
import java.util.Map;

/**
 * J07 反射
 * 场景：自己写一个迷你 Gson，把任意对象变成 JSON，不用提前知道它有哪些字段。
 * 看什么：同一段代码能处理两个不同的类；能读私有字段；代价是比直接调用慢。
 */
public class J07_Reflection {
    static class User { private final String name = "小明"; private final int age = 18; }
    static class Charger { private final String sn = "SN001"; private final double power = 7.0; private final boolean online = true; }

    /** 迷你 Gson：不认识 User，也不认识 Charger */
    static String toJson(Object object) throws IllegalAccessException {
        Map<String, Object> values = new LinkedHashMap<>();
        // 关键：运行时才问“你有哪些字段”
        for (Field field : object.getClass().getDeclaredFields()) {
            // 关键：私有的也能读
            field.setAccessible(true);
            values.put(field.getName(), field.get(object));
        }
        StringBuilder json = new StringBuilder("{");
        values.forEach((key, value) -> json.append(json.length() > 1 ? ", \"" : "\"").append(key)
                .append("\": ").append(value instanceof String ? "\"" + value + "\"" : value));
        return json.append('}').toString();
    }

    static class Plugin { public int add(int a, int b) { return a + b; } }

    public static void main(String[] args) throws Exception {
        System.out.println("== 同一个方法，处理不同的类 ==");
        // ① 传进去两个不同的类，toJson 里没有写它们的名字
        System.out.println("  " + toJson(new User()));
        System.out.println("  " + toJson(new Charger()));

        System.out.println("\n== 只知道名字，也能创建对象、调用方法 ==");
        // 名字可以来自配置文件
        Class<?> type = Class.forName(Plugin.class.getName());
        Object plugin = type.getDeclaredConstructor().newInstance();
        // ② 按名字找到方法，再让 plugin 执行它
        Method add = type.getMethod("add", int.class, int.class);
        System.out.println("  " + type.getSimpleName() + ".add(1, 2) = " + add.invoke(plugin, 1, 2));

        System.out.println("\n== 代价：调用 50 万次的用时 ==");
        Plugin direct = new Plugin();
        long sum = 0;
        // 前两轮热身，第三轮才计时
        for (int round = 0; round < 3; round++) {
            long start = System.nanoTime();
            // ③ 直接调用
            for (int i = 0; i < 500_000; i++) sum += direct.add(i, 1);
            long plain = System.nanoTime() - start;
            start = System.nanoTime();
            // ④ 反射，Method 只找一次
            for (int i = 0; i < 500_000; i++) sum += (int) add.invoke(plugin, i, 1);
            long reflect = System.nanoTime() - start;
            start = System.nanoTime();
            // ⑤ 反射，每次都重新找 Method
            for (int i = 0; i < 500_000; i++) sum += (int) type.getMethod("add", int.class, int.class).invoke(plugin, i, 1);
            long search = System.nanoTime() - start;
            if (round == 2) {
                System.out.printf("  直接调用           %6.1f 毫秒%n", plain / 1e6);
                System.out.printf("  反射（Method 存着用） %6.1f 毫秒%n", reflect / 1e6);
                System.out.printf("  反射（每次重新查找）  %6.1f 毫秒  ← 慢在这里，所以框架都会缓存%n", search / 1e6);
            }
        }
        if (sum == 0) System.out.println();
    }
}
