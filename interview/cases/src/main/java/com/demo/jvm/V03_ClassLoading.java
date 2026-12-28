package com.demo.jvm;

import java.io.InputStream;

/**
 * V03 类的加载
 * 场景：点“设置”时才第一次用到 Settings 类。
 * 看什么：什么时候才真正加载；初始化的先后顺序；同一个类被两个加载器加载，会变成两个不同的类。
 */
public class V03_ClassLoading {
    static void say(String text) { System.out.println("    " + text); }

    static class Parent {
        static { say("1. 父类的 static 代码块"); }
        { say("3. 父类的普通代码块"); }
        Parent() { say("4. 父类的构造方法"); }
    }

    static class Child extends Parent {
        static { say("2. 子类的 static 代码块"); }
        { say("5. 子类的普通代码块"); }
        Child() { say("6. 子类的构造方法"); }
    }

    static class Settings {
        // 编译时就算好了，直接抄到用的地方
        static final int VERSION = 3;
        static int count = 0;
        static { say("Settings 被初始化了"); }
    }

    /** 自己写的加载器：先自己找，不先问上级 */
    static class MyLoader extends ClassLoader {
        MyLoader() { super(V03_ClassLoading.class.getClassLoader()); }

        @Override protected Class<?> loadClass(String name, boolean resolve) throws ClassNotFoundException {
            // 其他的交给上级
            if (!name.equals(Child.class.getName()) && !name.equals(Parent.class.getName())) return super.loadClass(name, resolve);
            Class<?> loaded = findLoadedClass(name);
            if (loaded != null) return loaded;
            try (InputStream in = getParent().getResourceAsStream(name.replace('.', '/') + ".class")) {
                byte[] code = in.readAllBytes();
                return defineClass(name, code, 0, code.length);
            } catch (Exception e) { throw new ClassNotFoundException(name, e); }
        }
    }

    public static void main(String[] args) throws Exception {
        System.out.println("== 哪些动作会触发初始化 ==");
        // ① 只读常量、只建数组，都不会初始化
        System.out.println("  读常量 VERSION = " + Settings.VERSION + "       （没有初始化）");
        Settings[] array = new Settings[2];
        System.out.println("  创建数组，长度 " + array.length + "       （没有初始化）");
        System.out.println("  读普通静态变量：");
        // ② 读普通静态变量，才真的初始化
        System.out.println("  count = " + Settings.count);

        System.out.println("\n== 第一次 new 子类 ==");
        // ③ 第一次 new 子类，看先后顺序
        new Child();
        System.out.println("  第二次 new（static 只执行一次）");
        // ④ 再 new 一次，static 不再执行
        new Child();

        System.out.println("\n== 谁加载的（双亲委派：先问上级，上级没有才自己来） ==");
        System.out.println("  String   → " + (String.class.getClassLoader() == null ? "启动类加载器（最上级）" : ""));
        // ⑤ 一级一级往上找加载器
        for (ClassLoader loader = V03_ClassLoading.class.getClassLoader(); loader != null; loader = loader.getParent())
            System.out.println("  案例的类 → " + loader.getClass().getSimpleName());

        System.out.println("\n== 同一个类，换个加载器，就不是同一个类了 ==");
        // ⑥ 换一个加载器，加载同一个类
        Class<?> other = new MyLoader().loadClass(Child.class.getName());
        System.out.println("  名字一样吗？" + other.getName().equals(Child.class.getName()) + "，是同一个类吗？" + (other == Child.class));
        System.out.println("  热修复、插件化就是利用类加载的顺序和加载器来换代码（案例 A48）");
    }
}
