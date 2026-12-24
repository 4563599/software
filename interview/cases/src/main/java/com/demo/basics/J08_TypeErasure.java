package com.demo.basics;

import java.lang.reflect.ParameterizedType;
import java.lang.reflect.Type;
import java.util.ArrayList;
import java.util.List;

/**
 * J08 泛型的类型擦除
 * 场景：接口返回一个设备列表，解析后一取就崩；Gson 为什么要写 new TypeToken<List<Device>>(){}。
 * 看什么：List<Integer> 里真的塞进了字符串；取出来的时候才崩；怎么把类型“偷偷”留下来。
 */
public class J08_TypeErasure {

    // 模仿 Gson 的 TypeToken：做成抽象类，用的时候必须写 {}，也就是创建一个子类
    static abstract class TypeToken<T> {
        final Type type = ((ParameterizedType) getClass().getGenericSuperclass()).getActualTypeArguments()[0];
    }

    public static void main(String[] args) throws Exception {
        List<Integer> numbers = new ArrayList<>();
        List<String> words = new ArrayList<>();

        System.out.println("== 运行时，它们是同一个类 ==");
        System.out.println("  List<Integer> 和 List<String> 的 class 相同吗？" + (numbers.getClass() == words.getClass()));

        System.out.println("\n== 绕过编译检查，把字符串放进 List<Integer> ==");
        numbers.add(1);
        // numbers.add("二");                                        // 编译器会拦住
        List.class.getMethod("add", Object.class).invoke(numbers, "二");  // 关键：运行时方法的参数只是 Object，拦不住
        System.out.println("  现在里面是 " + numbers);
        try {
            int second = numbers.get(1);                            // 编译器在这里悄悄加了强转 (Integer)
            System.out.println(second);
        } catch (ClassCastException e) {
            System.out.println("  取出来才崩：" + e.getMessage().replaceAll(" \\(.*", ""));
        }

        System.out.println("\n== 局限：运行时不知道 T 是什么 ==");
        System.out.println("  new T()、T.class、x instanceof List<String> 都编译不过");

        System.out.println("\n== 办法：写成子类，类型就记在类的声明里 ==");
        System.out.println("  直接 new 列表：    " + words.getClass().getTypeParameters()[0] + "（只剩一个字母 E）");
        System.out.println("  TypeToken 加 {}： " + new TypeToken<List<String>>() { }.type);
    }
}
