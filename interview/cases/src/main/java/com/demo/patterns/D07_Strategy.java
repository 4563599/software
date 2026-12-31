package com.demo.patterns;

import java.util.*;

/**
 * D07 策略模式
 * 场景：充电费有三种算法：按度数、按时间、峰谷电价。用户可以随时换。
 * 看什么：坏写法是一长串 if；好写法每种算法一个类，换算法只换一个对象，还能自动选最便宜的。
 */
public class D07_Strategy {

    /** 坏写法：每加一种算法，都要改这个方法 */
    static double bad(String type, double energy, int minutes, int hour) {
        if (type.equals("度数")) return energy * 1.5;
        else if (type.equals("时间")) return minutes * 0.5;
        else if (type.equals("峰谷")) return energy * (hour >= 23 || hour < 7 ? 0.5 : 1.8);
        throw new IllegalArgumentException(type);
    }

    record Charge(double energy, int minutes, int hour) { }

    // 关键：算法都长一个样，所以能随便换
    interface Price { double of(Charge charge); }

    static class ByEnergy implements Price { @Override public double of(Charge c) { return c.energy() * 1.5; } }
    static class ByTime implements Price { @Override public double of(Charge c) { return c.minutes() * 0.5; } }
    static class ByPeak implements Price { @Override public double of(Charge c) { return c.energy() * (c.hour() >= 23 || c.hour() < 7 ? 0.5 : 1.8); } }

    static class Bill {
        private Price price = new ByEnergy();
        // 运行时随时换
        void use(Price price) { this.price = price; }
        double total(Charge charge) { return price.of(charge); }
    }

    public static void main(String[] args) {
        Map<String, Price> prices = new LinkedHashMap<>();
        prices.put("按度数", new ByEnergy());
        prices.put("按时间", new ByTime());
        prices.put("峰谷价", new ByPeak());
        // ① 新算法：加一行，其他都不用改
        prices.put("会员价", c -> new ByEnergy().of(c) * 0.8);

        Map<String, Charge> cases = new LinkedHashMap<>();
        cases.put("半夜慢充 20 度，3 小时", new Charge(20, 180, 1));
        cases.put("中午快充 20 度，20 分钟", new Charge(20, 20, 12));

        Bill bill = new Bill();
        cases.forEach((name, charge) -> {
            System.out.println("== " + name + " ==");
            String best = null;
            double low = Double.MAX_VALUE;
            for (Map.Entry<String, Price> item : prices.entrySet()) {
                // ② 关键：换算法，就是换一个对象
                bill.use(item.getValue());
                double total = bill.total(charge);
                System.out.printf("  %s %6.1f 元 %s%n", item.getKey(), total, "█".repeat((int) (total / 3)));
                if (total < low) { low = total; best = item.getKey(); }
            }
            System.out.println("  → 自动选最便宜的：" + best + "\n");
        });
        // ③ 坏写法：算出来一样，但全挤在一串 if 里
        System.out.println("坏写法算出来一样（" + bad("峰谷", 20, 180, 1) + " 元），但每加一种都要去改那一长串 if。");
        System.out.println("Android 里的例子：动画插值器 Interpolator（案例 A17）、RecyclerView 的 LayoutManager（案例 A24）");
    }
}
