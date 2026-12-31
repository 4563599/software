package com.demo.cases

import android.os.Handler
import android.os.Looper
import com.demo.*
import java.lang.reflect.Method
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.Executors

/**
 * A50 EventBus 的原理
 * 场景：支付成功后，首页、订单页、个人页都要刷新，但它们互相不认识。
 * 下面 40 行的 MiniBus，和真的 EventBus 是一个原理。
 */
class A50_EventBuses : CasePage() {
    class Paid(val money: Int)
    class LoggedOut

    inner class Home { @Listen(main = true) fun refresh(event: Paid) { good("    首页刷新：花了 ${event.money} 元，线程 ${Thread.currentThread().name}") } }
    inner class Orders { @Listen(main = false) fun save(event: Paid) { good("    订单存进数据库，线程 ${Thread.currentThread().name}") }; @Listen fun clear(event: LoggedOut) { good("    订单页清空") } }

    override fun build() {
        val bus = MiniBus(); val home = Home(); val orders = Orders()
        // ① 注册：记进通讯录
        buttons("两个页面都注册" to { bus.register(home); bus.register(orders); log("通讯录：\n" + bus.text()) },
            // ② 发一个事件：两个页面都收到
            "发“支付成功”" to { log("→ 主线程发 Paid"); bus.post(Paid(30)) },
            "在子线程里发" to { Thread({ log("→ ${Thread.currentThread().name} 发 Paid"); bus.post(Paid(50)) }, "支付线程").start() },
            // ③ 换一种事件：只有订单页收到
            "发“退出登录”" to { log("→ 发 LoggedOut，只有订单页关心"); bus.post(LoggedOut()) },
            // ④ 注销：不注销就会泄漏
            "首页注销" to { bus.unregister(home); log("首页注销了。忘了注销，总线就一直拿着它，会泄漏") })
        text("三步：\n1. register：用反射找出带注解的方法，按“参数的类型”记进通讯录。\n2. post：按事件的类型去查通讯录。\n3. 按注解上写的线程，挨个调用。\n\n真的 EventBus 可以在编译时先生成好索引，省掉反射。缺点：谁发的、谁收的很难查，新项目用 SharedFlow 或 LiveData。")
    }
}

@Retention(AnnotationRetention.RUNTIME) @Target(AnnotationTarget.FUNCTION)
annotation class Listen(val main: Boolean = true)

class MiniBus {
    private class Item(val owner: Any, val method: Method, val main: Boolean)
    // 关键 1：通讯录，key 是事件的类型
    private val book = HashMap<Class<*>, CopyOnWriteArrayList<Item>>()
    private val main = Handler(Looper.getMainLooper()); private val pool = Executors.newSingleThreadExecutor { Thread(it, "总线的后台线程") }

    @Synchronized fun register(owner: Any) {
        for (method in owner.javaClass.declaredMethods) {
            // 关键 2：反射找带注解的方法
            val mark = method.getAnnotation(Listen::class.java) ?: continue
            val list = book.getOrPut(method.parameterTypes[0]) { CopyOnWriteArrayList() }
            if (list.none { it.owner === owner && it.method == method }) list += Item(owner, method.apply { isAccessible = true }, mark.main)
        }
    }
    @Synchronized fun unregister(owner: Any) = book.values.forEach { list -> list.removeAll { it.owner === owner } }

    fun post(event: Any) {
        for (item in synchronized(this) { book[event.javaClass]?.toList() } ?: emptyList<Item>()) {
            val run = Runnable { item.method.invoke(item.owner, event) }
            val here = Looper.myLooper() == Looper.getMainLooper()
            // 关键 3：线程不对就切过去
            if (item.main == here) run.run() else if (item.main) main.post(run) else pool.execute(run)
        }
    }
    fun text() = book.entries.joinToString("\n") { (type, list) -> "        ${type.simpleName} → ${list.joinToString { it.owner.javaClass.simpleName + "." + it.method.name }}" }
}
