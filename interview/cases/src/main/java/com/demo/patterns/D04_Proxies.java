package com.demo.patterns;

import java.lang.annotation.*;
import java.lang.reflect.*;
import java.util.Arrays;

/**
 * D04 代理模式：静态代理、动态代理
 * 场景：给所有接口方法加上“打印用时”；自己写一个迷你 Retrofit。
 * 看什么：静态代理每个方法都要手写；动态代理一段代码管所有接口；只写接口、没写实现，也能发请求。
 */
public class D04_Proxies {
    interface UserApi { String login(String name); String logout(); }
    interface OrderApi { String list(int page); }

    static class RealUser implements UserApi {
        @Override public String login(String name) { pause(30); return name + " 登录成功"; }
        @Override public String logout() { pause(10); return "已退出"; }
    }
    static class RealOrder implements OrderApi { @Override public String list(int page) { pause(20); return "第 " + page + " 页订单"; } }

    static void pause(int ms) { try { Thread.sleep(ms); } catch (InterruptedException ignored) { } }

    /** 静态代理：自己写一个类包住它。UserApi 有几个方法就写几遍，OrderApi 还要再写一个类 */
    static class LogUser implements UserApi {
        private final UserApi real;
        LogUser(UserApi real) { this.real = real; }
        @Override public String login(String name) { System.out.println("  [静态] login 开始"); String result = real.login(name); System.out.println("  [静态] login 结束"); return result; }
        @Override public String logout() { System.out.println("  [静态] logout 开始"); String result = real.logout(); System.out.println("  [静态] logout 结束"); return result; }
    }

    /** 动态代理：一段代码，什么接口都能包 */
    @SuppressWarnings("unchecked")
    static <T> T log(Class<T> type, T real) {
        InvocationHandler handler = (proxy, method, args) -> {      // 关键：调任何方法，都会走到这里
            long start = System.nanoTime();
            Object result = method.invoke(real, args);              // 再交给真正的对象
            System.out.printf("  [动态] %s%s 用时 %d 毫秒%n", method.getName(), args == null ? "[]" : Arrays.toString(args), (System.nanoTime() - start) / 1_000_000);
            return result;
        };
        return (T) Proxy.newProxyInstance(type.getClassLoader(), new Class<?>[]{type}, handler);
    }

    // ---- 迷你 Retrofit ----
    @Retention(RetentionPolicy.RUNTIME) @interface GET { String value(); }
    @Retention(RetentionPolicy.RUNTIME) @interface Path { String value(); }
    interface GitHub { @GET("/users/{name}/repos") String repos(@Path("name") String name); }        // 只有接口，没有实现

    @SuppressWarnings("unchecked")
    static <T> T retrofit(String host, Class<T> type) {
        return (T) Proxy.newProxyInstance(type.getClassLoader(), new Class<?>[]{type}, (proxy, method, args) -> {
            String url = method.getAnnotation(GET.class).value();   // 读方法上的注解
            Annotation[][] marks = method.getParameterAnnotations();
            for (int i = 0; i < marks.length; i++) for (Annotation mark : marks[i])
                if (mark instanceof Path) url = url.replace("{" + ((Path) mark).value() + "}", String.valueOf(args[i]));
            return "GET " + host + url;                             // 真正的 Retrofit 在这里交给 OkHttp 去请求
        });
    }

    public static void main(String[] args) {
        System.out.println("== 静态代理 ==");
        UserApi user = new LogUser(new RealUser());
        System.out.println("  " + user.login("小明"));

        System.out.println("\n== 动态代理：两个不同的接口，用同一段代码 ==");
        UserApi user2 = log(UserApi.class, new RealUser());
        user2.login("小明");
        user2.logout();
        OrderApi order = log(OrderApi.class, new RealOrder());
        order.list(1);
        System.out.println("  真正的类名是 " + user2.getClass().getSimpleName() + "，是运行时生成的");

        System.out.println("\n== 迷你 Retrofit：接口没有写实现，也能用 ==");
        System.out.println("  " + retrofit("https://api.github.com", GitHub.class).repos("octocat"));

        System.out.println("\n== 限制：只能代理接口 ==");
        try { Proxy.newProxyInstance(RealUser.class.getClassLoader(), new Class<?>[]{RealUser.class}, (p, m, a) -> null); }
        catch (IllegalArgumentException e) { System.out.println("  代理普通的类会报错：RealUser is not an interface"); }
    }
}
