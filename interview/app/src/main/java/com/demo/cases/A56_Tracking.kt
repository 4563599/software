package com.demo.cases

import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityEvent
import android.widget.TextView
import com.demo.*
import java.lang.reflect.InvocationHandler
import java.lang.reflect.InvocationTargetException
import java.lang.reflect.Proxy

/**
 * A56 数据埋点、AOP
 * 场景：老板要知道每个按钮被点了几次。一个个加代码太累，还容易漏。
 */
class A56_Tracking : CasePage() {
    override fun build() {
        title("1. 手动埋点：每个按钮都写一句")
        // ① 错：每个按钮都要自己写一句，忘了就没有数据
        buttons("充电" to { log("业务：开始充电"); track("手动", "点了 充电") }, "预约（忘了写）" to { log("业务：预约成功") })

        title("2. 自动埋点：统一接管点击")
        val box = FlowLayout(requireContext())
        // ② 对：业务代码里没有一句埋点
        for (name in listOf("收藏", "分享", "导航")) box.addView(requireContext().button(name) { log("业务：$name") })
        add(box)
        hook(box)
        text("页面的打开、停留多久，用 ActivityLifecycleCallbacks 也能自动记（App.kt 里就有）。")
        onClose(Events.listen("life") { track("自动", it) })

        title("3. AOP：把“检查登录”从业务里拿出来")
        var logged = false
        val real = object : Shop { override fun look() = "桩的列表"; override fun buy() = "下单成功" }
        // ③ 关键：所有方法都先经过这里
        val shop = Proxy.newProxyInstance(Shop::class.java.classLoader, arrayOf(Shop::class.java), InvocationHandler { _, method, args ->
            val start = System.nanoTime()
            // ④ 有 @NeedLogin 这个记号，就先检查登录
            if (method.isAnnotationPresent(NeedLogin::class.java) && !logged) { bad("AOP：${method.name} 要先登录，拦下了"); return@InvocationHandler "没有下单" }
            val result = try { method.invoke(real, *(args ?: emptyArray())) } catch (e: InvocationTargetException) { throw e.targetException }
            log("AOP：${method.name} 用了 ${(System.nanoTime() - start) / 1000} 微秒")
            result
        }) as Shop
        // ⑤ 业务只管调用，不写检查，也不写计时
        buttons("看列表" to { good(shop.look()) }, "下单" to { val answer = shop.buy(); if (logged) good(answer) else log("业务得到：$answer") }, "登录 / 退出" to { logged = !logged; log(if (logged) "登录了" else "退出了") })
        text("动态代理只能管接口。要管所有方法，就在编译时改字节码：AspectJ、ASM（插桩）。常见用处：埋点、检查登录、检查权限、防止连点、统计用时。")
    }

    interface Shop { fun look(): String; @NeedLogin fun buy(): String }
    @Retention(AnnotationRetention.RUNTIME) annotation class NeedLogin

    private fun track(kind: String, text: String) = good("埋点（$kind）：$text")

    /** 给里面每个 View 装上监听 */
    private fun hook(view: View) {
        view.accessibilityDelegate = object : View.AccessibilityDelegate() {
            override fun sendAccessibilityEvent(host: View, type: Int) {
                super.sendAccessibilityEvent(host, type)
                // 关键：系统在每次点击后都会调这里
                if (type == AccessibilityEvent.TYPE_VIEW_CLICKED) track("自动", "点了 ${(host as? TextView)?.text ?: host.javaClass.simpleName}，位置 ${path(host)}")
            }
        }
        if (view is ViewGroup) for (i in 0 until view.childCount) hook(view.getChildAt(i))
    }
    private fun path(view: View): String { val parent = view.parent as? ViewGroup ?: return ""; return "${parent.javaClass.simpleName}[${parent.indexOfChild(view)}]" }
}
