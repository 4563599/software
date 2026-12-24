package com.demo.basics;

import java.util.ArrayList;
import java.util.List;

/**
 * J05 深拷贝与浅拷贝
 * 场景：点“再来一单”，复制旧订单后加一份薯条，旧订单不应该跟着变。
 * 看什么：浅拷贝把旧订单也改了；深拷贝没有。
 */
public class J05_CopyOrder {

    static class Order implements Cloneable {
        String address;
        List<String> foods = new ArrayList<>();

        Order(String address, String... foods) {
            this.address = address;
            this.foods.addAll(List.of(foods));
        }

        Order shallow() {
            try { return (Order) super.clone(); }       // 只复制最外层，foods 还是同一个列表
            catch (CloneNotSupportedException e) { throw new AssertionError(e); }
        }

        Order deep() {
            Order copy = shallow();
            copy.foods = new ArrayList<>(foods);        // 关键：里面的列表也复制一份
            return copy;
        }

        @Override public String toString() { return address + " " + foods; }
    }

    public static void main(String[] args) {
        System.out.println("== 浅拷贝 ==");
        Order old = new Order("公司", "汉堡", "可乐");
        Order again = old.shallow();
        again.address = "家";
        again.foods.add("薯条");
        System.out.println("  新订单 " + again);
        System.out.println("  旧订单 " + old + "   ← 旧订单也多了薯条！地址没变，因为换的是整个字符串");
        System.out.println("  两个订单的列表是同一个吗？" + (old.foods == again.foods));

        System.out.println("\n== 深拷贝 ==");
        old = new Order("公司", "汉堡", "可乐");
        again = old.deep();
        again.address = "家";
        again.foods.add("薯条");
        System.out.println("  新订单 " + again);
        System.out.println("  旧订单 " + old + "   ← 没有受影响");
        System.out.println("  两个订单的列表是同一个吗？" + (old.foods == again.foods));
    }
}
