package com.demo.patterns;

import java.util.*;
import java.util.function.Consumer;

/**
 * D09 项目里常见的设计模式
 * 场景：充电页面。状态变了要刷新界面，老接口的数据格式不一样，还想给请求加上重试。
 * 看什么：观察者、适配器、装饰者、模板方法，四个小例子，每个只有几行。
 */
public class D09_PatternsInProject {

    // 1. 观察者：状态一变，关心的人都收到。LiveData、点击监听、EventBus 都是
    static class State {
        private final List<Consumer<String>> watchers = new ArrayList<>();
        void observe(Consumer<String> watcher) { watchers.add(watcher); }
        // 不用知道是谁在看
        void set(String value) { for (Consumer<String> watcher : watchers) watcher.accept(value); }
    }

    // 2. 适配器：把对不上的接口接起来，像转换插头。RecyclerView.Adapter 就是
    interface Battery { int percent(); }
    // 老设备返回的格式，不能改
    static class OldDevice { String getSoc() { return "SOC=0.8"; } }
    static class OldDeviceAdapter implements Battery {
        private final OldDevice device;
        OldDeviceAdapter(OldDevice device) { this.device = device; }
        @Override public int percent() { return (int) (Double.parseDouble(device.getSoc().split("=")[1]) * 100); }
    }

    // 3. 装饰者：外面包一层，多一个功能，里面不用改。BufferedInputStream、ContextWrapper 都是
    interface Api { String get() throws Exception; }
    static Api retry(Api real, int times) {
        return () -> {
            for (int i = 1; ; i++) {
                try { return real.get(); }
                catch (Exception e) { System.out.println("    第 " + i + " 次失败：" + e.getMessage()); if (i == times) throw e; }
            }
        };
    }

    // 4. 模板方法：流程固定，细节留给子类。BaseActivity、AsyncTask 都是
    static abstract class BasePage {
        final void open() { System.out.println("    显示加载中"); System.out.println("    内容：" + load()); System.out.println("    隐藏加载中"); }
        abstract String load();
    }

    public static void main(String[] args) throws Exception {
        System.out.println("== 1. 观察者 ==");
        State state = new State();
        state.observe(value -> System.out.println("    页面显示：" + value));
        state.observe(value -> System.out.println("    通知栏显示：" + value));
        System.out.println("  只改一次状态：");
        // ① 只改一次，两个地方都收到
        state.set("充电中");

        System.out.println("\n== 2. 适配器 ==");
        Battery battery = new OldDeviceAdapter(new OldDevice());
        // ② 中间加一个转换插头，两边都不用改
        System.out.println("  老设备返回 SOC=0.8，页面要的是整数 → " + battery.percent() + "%");

        System.out.println("\n== 3. 装饰者 ==");
        int[] times = {0};
        Api unstable = () -> { if (++times[0] < 3) throw new java.io.IOException("网络断开"); return "拿到了"; };
        // ③ 外面包一层，多了“失败了重试”
        System.out.println("  结果：" + retry(unstable, 3).get());

        System.out.println("\n== 4. 模板方法 ==");
        // ④ 流程在父类里，这里只写“内容是什么”
        new BasePage() { @Override String load() { return "订单列表"; } }.open();

        System.out.println("\n回答时挑两三个自己真的用过的，说清楚：原来有什么问题，用了之后好在哪。");
        System.out.println("其他：单例 D01、工厂 D03、代理 D04、建造者 D05、策略 D07、责任链 D08");
    }
}
