package com.demo.patterns;

import java.util.*;

/**
 * D02 面向对象的六大原则
 * 场景：充电完成后通知用户。先有短信，后来要加推送，再后来要加邮件。
 * 看什么：坏写法每加一种都要改老代码；好写法只加一个新类，老代码一行不动。
 */
public class D02_SolidPrinciples {

    /** 坏写法：一个类什么都管，每加一种通知都要来改这里 */
    static class BadNotifier {
        void send(String type, String text) {
            if (type.equals("短信")) System.out.println("  发短信：" + text);
            // 第一次改
            else if (type.equals("推送")) System.out.println("  发推送：" + text);
            // 要加邮件？又得改这里，还可能把前面的改坏
            else System.out.println("  不认识「" + type + "」，用户没有收到！");
        }
    }

    // 接口隔离：只有必须的一个方法
    interface Channel { void send(String text); }

    static class Sms implements Channel { @Override public void send(String text) { System.out.println("  发短信：" + text); } }
    static class Push implements Channel { @Override public void send(String text) { System.out.println("  发推送：" + text); } }
    // 开闭原则：新功能 = 新的类
    static class Mail implements Channel { @Override public void send(String text) { System.out.println("  发邮件：" + text); } }

    // 单一职责：只管“发给所有渠道”
    static class Notifier {
        private final List<Channel> channels;
        // 依赖倒置：只认识接口，不认识具体的类
        Notifier(Channel... channels) { this.channels = List.of(channels); }
        void done(String sn) { for (Channel channel : channels) channel.send(sn + " 充电完成"); }
    }

    /** 里氏替换：子类要能放心代替父类 */
    static class Bird { String move() { return "飞过去"; } }
    // 违反了
    static class Penguin extends Bird { @Override String move() { throw new UnsupportedOperationException("企鹅不会飞"); } }

    /** 迪米特法则：只和直接的朋友说话 */
    static class Wallet { int money = 100; }
    static class Person {
        private final Wallet wallet = new Wallet();
        Wallet wallet() { return wallet; }
        boolean pay(int price) { if (wallet.money < price) return false; wallet.money -= price; return true; }
    }

    public static void main(String[] args) {
        System.out.println("== 坏写法：需求说要加邮件 ==");
        BadNotifier bad = new BadNotifier();
        // ① 加了“邮件”，老代码不认识，用户没收到
        for (String type : new String[]{"短信", "推送", "邮件"}) bad.send(type, "SN001 充电完成");

        System.out.println("\n== 好写法：加一个 Mail 类就行，Notifier 不用改 ==");
        // ② 多传一个 new Mail()，老代码一行没改
        new Notifier(new Sms(), new Push(), new Mail()).done("SN001");

        System.out.println("\n== 换成假的，测试时就不会真的发短信 ==");
        List<String> sent = new ArrayList<>();
        // ③ 传一个假的进去，只记下来，不真的发
        new Notifier(sent::add).done("SN002");
        System.out.println("  测试检查到：" + sent);

        System.out.println("\n== 里氏替换：把子类当父类用，不能出意外 ==");
        for (Bird bird : new Bird[]{new Bird(), new Penguin()}) {
            // ④ 把企鹅当成鸟来用，一调就崩
            try { System.out.println("  " + bird.getClass().getSimpleName() + " " + bird.move()); }
            catch (UnsupportedOperationException e) { System.out.println("  Penguin 崩了：" + e.getMessage() + "  ← 企鹅就不该继承“会飞的鸟”"); }
        }

        System.out.println("\n== 迪米特：收银员不该伸手进顾客的钱包 ==");
        Person person = new Person();
        // 坏：直接动别人的钱包，不够了也不知道
        person.wallet().money -= 30;
        System.out.println("  坏写法：person.wallet().money -= 30");
        // ⑤ 让对方自己付钱，不够会说
        System.out.println("  好写法：person.pay(30) → " + person.pay(30) + "，person.pay(100) → " + person.pay(100) + "（钱不够）");
    }
}
