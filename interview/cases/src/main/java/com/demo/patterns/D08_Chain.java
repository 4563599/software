package com.demo.patterns;

import java.util.*;

/**
 * D08 责任链模式
 * 场景：发一个网络请求，要依次加登录信息、看缓存、打日志，最后才真的发出去。这就是 OkHttp 的拦截器。
 * 看什么：请求一层层进去，结果一层层出来；中间任何一层都能直接返回，后面就不执行了。
 */
public class D08_Chain {
    record Request(String url, Map<String, String> headers) {
        Request with(String key, String value) { Map<String, String> all = new LinkedHashMap<>(headers); all.put(key, value); return new Request(url, all); }
    }

    interface Interceptor { String intercept(Chain chain); }

    static class Chain {
        private final List<Interceptor> all; private final int index; final Request request;
        Chain(List<Interceptor> all, int index, Request request) { this.all = all; this.index = index; this.request = request; }

        String proceed(Request next) {                              // 关键：交给下一个人，等他的结果
            return all.get(index).intercept(new Chain(all, index + 1, next));
        }
    }

    static void say(int level, String text) { System.out.println("  " + "    ".repeat(level) + text); }

    public static void main(String[] args) {
        Map<String, String> saved = new HashMap<>();

        Interceptor log = chain -> {
            say(0, "→ 日志：开始 " + chain.request.url());
            long start = System.nanoTime();
            String result = chain.proceed(chain.request);
            say(0, "← 日志：结束，用时 " + (System.nanoTime() - start) / 1_000_000 + " 毫秒");
            return result;
        };
        Interceptor token = chain -> {
            say(1, "→ 登录信息：加上 token");
            String result = chain.proceed(chain.request.with("token", "abc"));     // 改一改请求，再往下传
            say(1, "← 登录信息：什么都不用做");
            return result;
        };
        Interceptor cache = chain -> {
            String old = saved.get(chain.request.url());
            if (old != null) { say(2, "→ 缓存：有！直接返回，后面的不用执行了"); return old; }   // 关键：可以在这里截住
            say(2, "→ 缓存：没有，继续");
            String result = chain.proceed(chain.request);
            saved.put(chain.request.url(), result);
            say(2, "← 缓存：存起来");
            return result;
        };
        Interceptor network = chain -> {
            say(3, "真正发请求，带着 " + chain.request.headers());
            try { Thread.sleep(80); } catch (InterruptedException ignored) { }
            return "桩列表";
        };

        List<Interceptor> all = List.of(log, token, cache, network);
        System.out.println("== 第一次请求 ==");
        System.out.println("  结果：" + new Chain(all, 0, null).proceed(new Request("/chargers", Map.of())));
        System.out.println("\n== 第二次请求同一个地址 ==");
        System.out.println("  结果：" + new Chain(all, 0, null).proceed(new Request("/chargers", Map.of())));

        System.out.println("\n== 换顺序，结果就不同：缓存放在日志前面，第二次就没有日志了 ==");
        System.out.println("  结果：" + new Chain(List.of(cache, log, token, network), 0, null).proceed(new Request("/chargers", Map.of())));
        System.out.println("\n其他例子：View 的事件分发（案例 A19）、请假一级级审批。真正的 OkHttp 看案例 A41。");
    }
}
