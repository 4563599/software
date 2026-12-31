package com.demo.patterns;

/**
 * D03 三种工厂模式
 * 场景：扫码后，按类型创建充电桩；换一个品牌，整套东西都要跟着换。
 * 看什么：简单工厂、工厂方法、抽象工厂分别解决什么问题，加新类型时要改哪里。
 */
public class D03_Factories {
    interface Charger { String name(); }
    record Ac() implements Charger { @Override public String name() { return "慢充桩 7kW"; } }
    record Dc() implements Charger { @Override public String name() { return "快充桩 60kW"; } }
    record Super() implements Charger { @Override public String name() { return "超充桩 480kW"; } }

    /** 1. 简单工厂：一个方法管所有。好懂，但加新类型要改它 */
    static class SimpleFactory {
        static Charger create(String type) {
            switch (type) {
                case "AC": return new Ac();
                case "DC": return new Dc();
                default: throw new IllegalArgumentException("不认识 " + type);
            }
        }
    }

    /** 2. 工厂方法：一种产品配一个工厂。加新类型只加新类，不改旧的 */
    interface ChargerFactory { Charger create(); }
    static class SuperFactory implements ChargerFactory { @Override public Charger create() { return new Super(); } }

    // 完全不知道具体是哪种
    static void install(ChargerFactory factory) { System.out.println("  安装 " + factory.create().name()); }

    /** 3. 抽象工厂：一次创建一整套，保证互相配得上 */
    interface BrandFactory { String charger(); String card(); String app(); }
    static class BrandA implements BrandFactory {
        @Override public String charger() { return "甲牌桩"; } @Override public String card() { return "甲牌卡"; } @Override public String app() { return "甲牌 App"; }
    }
    static class BrandB implements BrandFactory {
        @Override public String charger() { return "乙牌桩"; } @Override public String card() { return "乙牌卡"; } @Override public String app() { return "乙牌 App"; }
    }

    static void sell(BrandFactory brand) { System.out.println("  一套：" + brand.charger() + " + " + brand.card() + " + " + brand.app()); }

    public static void main(String[] args) {
        System.out.println("== 没有工厂 ==");
        System.out.println("  到处写 new Ac()，以后换成 AcV2，要改几十个地方");

        System.out.println("\n== 1. 简单工厂：告诉它类型 ==");
        for (String type : new String[]{"AC", "DC", "SUPER"}) {
            // ① 告诉它类型，它给你造；“SUPER”它不认识
            try { System.out.println("  " + type + " → " + SimpleFactory.create(type).name()); }
            catch (IllegalArgumentException e) { System.out.println("  " + type + " → " + e.getMessage() + "，要去改工厂里的 switch"); }
        }

        System.out.println("\n== 2. 工厂方法：来了超充，只加两个新类 ==");
        // ② 传进去的是“怎么造”，install 不知道是哪种桩
        install(Ac::new);
        install(new SuperFactory());

        System.out.println("\n== 3. 抽象工厂：换品牌只换一个对象，不会甲牌桩配乙牌卡 ==");
        // ③ 换品牌只换这一个对象，桩、卡、App 跟着一起换
        sell(new BrandA());
        sell(new BrandB());

        System.out.println("\nAndroid 里的例子：LayoutInflater.Factory（按标签名创建 View）、ViewModelProvider.Factory、BitmapFactory");
    }
}
