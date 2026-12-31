package com.demo.basics;

/**
 * J01 抽象类与接口
 * 场景：充电桩分慢充和快充，充电流程一样，功率不同；只有一部分能预约。
 * 看什么：共同流程在抽象类里只写一次；“能预约”是额外能力，用接口，随便哪个类都能加。
 */
public class J01_AbstractVsInterface {

    // 抽象类 = “是什么”：放共同的数据和流程，子类只补上不同的那一步
    static abstract class Charger {
        // 抽象类能有自己的变量，接口不行
        private final String name;
        private double used;

        // 抽象类有构造方法，接口没有
        Charger(String name) { this.name = name; }

        // 关键：只有这一步不同，留给子类写
        abstract double power();

        // 关键：流程写死在父类，所有子类共用
        final void charge(int hours) {
            used += power() * hours;
            System.out.printf("  %s 充 %d 小时：%.0f 度，累计 %.0f 度%n", name, hours, power() * hours, used);
        }
    }

    // 接口 = “能做什么”：一个类可以实现好几个
    interface Bookable {
        void book(String time);

        default void cancel() { System.out.println("  预约已取消（接口的默认方法，不用每个类都写）"); }
    }

    interface Lockable { void lock(); }

    static class SlowCharger extends Charger {
        SlowCharger() { super("慢充桩"); }
        @Override double power() { return 7; }
    }

    // 只能继承一个类，但可以同时实现多个接口
    static class FastCharger extends Charger implements Bookable, Lockable {
        FastCharger() { super("快充桩"); }
        @Override double power() { return 60; }
        @Override public void book(String time) { System.out.println("  快充桩已预约 " + time); }
        @Override public void lock() { System.out.println("  地锁已降下"); }
    }

    // 停车位不是充电桩，但也能预约：没有继承关系的类，用接口照样能一起处理
    static class ParkingLot implements Bookable {
        @Override public void book(String time) { System.out.println("  停车位已预约 " + time); }
    }

    public static void main(String[] args) {
        System.out.println("== 抽象类：同一套流程，功率不同 ==");
        // ① 两种桩走同一个 charge()，只有功率各算各的
        for (Charger charger : new Charger[]{new SlowCharger(), new FastCharger()}) {
            charger.charge(1);
            charger.charge(2);
        }

        System.out.println("\n== 接口：不管是什么，能预约就行 ==");
        // ② 一个是桩，一个是车位，都能放进 Bookable 数组里一起预约
        for (Bookable item : new Bookable[]{new FastCharger(), new ParkingLot()}) item.book("18:00");
        // ③ 停车位没有写 cancel()，用的是接口里的默认方法
        new ParkingLot().cancel();

        System.out.println("\n== 判断有没有这个能力 ==");
        // ④ 问一问：这个对象有没有“能预约”这个能力
        System.out.println("  慢充桩能预约吗？" + (new SlowCharger() instanceof Bookable));
        System.out.println("  快充桩能预约吗？" + ((Charger) new FastCharger() instanceof Bookable));
    }
}
