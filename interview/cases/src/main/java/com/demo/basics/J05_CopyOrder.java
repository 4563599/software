package com.demo.basics;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/**
 * J05 深拷贝与浅拷贝
 * 场景：点“再来一单”，复制旧订单后加一份薯条，旧订单不应该跟着变。
 * 看什么：浅拷贝把旧订单也改了；深拷贝没有。
 */
public class J05_CopyOrder {

    /** 一张订单：地址是一段文字，菜单是一个列表 */
    static class Order implements Cloneable {
        String address;
        List<String> foods = new ArrayList<>();

        Order(String address, String... foods) {
            this.address = address;
            this.foods.addAll(Arrays.asList(foods));
        }

        /** 错误：浅拷贝，只复制最外层 */
        Order wrongCopy() {
            try {
                // 关键：foods 只抄了“列表在哪里”，两张订单共用一个列表
                return (Order) super.clone();
            } catch (CloneNotSupportedException e) {
                throw new AssertionError(e);
            }
        }

        /** 正确：深拷贝，里面的列表也复制一份 */
        Order deepCopy() {
            Order copy = wrongCopy();
            // 关键：只多这一行，新订单有了自己的列表
            copy.foods = new ArrayList<>(foods);
            return copy;
        }

        @Override public String toString() { return address + " " + foods; }
    }

    public static void main(String[] args) {
        System.out.println("== 错误写法：浅拷贝 ==");
        // ① 旧订单
        Order old = new Order("公司", "汉堡", "可乐");
        // ② 再来一单
        Order again = old.wrongCopy();
        // ③ 换地址：只影响新订单
        again.address = "家";
        // ④ 加薯条：改的是共用的列表
        again.foods.add("薯条");
        System.out.println("新订单 " + again);
        System.out.println("× 旧订单 " + old + "  ④ 也多了薯条");
        System.out.println("同一个列表吗？" + (old.foods == again.foods));

        System.out.println("== 正确写法：深拷贝 ==");
        // ① 旧订单，和上面一样
        old = new Order("公司", "汉堡", "可乐");
        // ② 只有这一步不同
        again = old.deepCopy();
        // ③ 换地址
        again.address = "家";
        // ④ 加薯条：改的是自己的列表
        again.foods.add("薯条");
        System.out.println("新订单 " + again);
        System.out.println("√ 旧订单 " + old + "  ④ 没有受影响");
        System.out.println("同一个列表吗？" + (old.foods == again.foods));
    }
}
