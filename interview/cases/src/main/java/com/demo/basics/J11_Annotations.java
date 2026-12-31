package com.demo.basics;

import java.lang.annotation.*;
import java.lang.reflect.Field;
import java.util.ArrayList;
import java.util.List;

/**
 * J11 注解
 * 场景：提交充电设置前检查参数。用注解写规则，一个方法检查所有的类。
 * 看什么：注解自己什么都不做，是读它的代码在干活；保留到什么时候由 @Retention 决定。
 */
public class J11_Annotations {

    // 关键：留到运行时，反射才读得到
    @Retention(RetentionPolicy.RUNTIME)
    // 只能写在字段上
    @Target(ElementType.FIELD)
    @interface Range { int min(); int max(); String name(); }

    // 编译完就没了，只给编译器或工具看
    @Retention(RetentionPolicy.SOURCE)
    @Target(ElementType.FIELD)
    @interface JustNote { }

    static class Settings {
        @Range(min = 6, max = 32, name = "电流") @JustNote int current;
        @Range(min = 1, max = 100, name = "目标电量") int percent;

        Settings(int current, int percent) { this.current = current; this.percent = percent; }
    }

    /** 不加注解的写法：每个类、每个字段都要写一遍 */
    static List<String> checkByHand(Settings settings) {
        List<String> errors = new ArrayList<>();
        if (settings.current < 6 || settings.current > 32) errors.add("电流要在 6 到 32 之间");
        if (settings.percent < 1 || settings.percent > 100) errors.add("目标电量要在 1 到 100 之间");
        return errors;
    }

    /** 注解的写法：只写一次，以后加字段、加类都不用改这里 */
    static List<String> check(Object object) throws IllegalAccessException {
        List<String> errors = new ArrayList<>();
        for (Field field : object.getClass().getDeclaredFields()) {
            // 关键：读出注解里写的规则
            Range range = field.getAnnotation(Range.class);
            if (range == null) continue;
            field.setAccessible(true);
            int value = field.getInt(object);
            if (value < range.min() || value > range.max())
                errors.add(range.name() + "要在 " + range.min() + " 到 " + range.max() + " 之间，现在是 " + value);
        }
        return errors;
    }

    public static void main(String[] args) throws Exception {
        // ① 两份设置，一份合格，一份不合格
        Settings good = new Settings(16, 80), bad = new Settings(64, 0);
        System.out.println("== 手写检查 ==");
        // ② 手写：每个字段写一个 if
        System.out.println("  " + checkByHand(bad));
        System.out.println("\n== 注解检查 ==");
        System.out.println("  电流 16、电量 80 → " + check(good));
        // ③ 注解：读标签，再检查
        System.out.println("  电流 64、电量 0  → " + check(bad));

        System.out.println("\n== 运行时还看得到哪些注解 ==");
        // ④ 用反射看字段上还剩哪些标签
        for (Annotation annotation : Settings.class.getDeclaredField("current").getAnnotations())
            System.out.println("  " + annotation.annotationType().getSimpleName());
        System.out.println("  @JustNote 不见了，因为它是 SOURCE，编译后就丢掉了");
    }
}
