package com.demo.cases

import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.LifecycleRegistry
import androidx.lifecycle.MutableLiveData
import com.demo.*

/**
 * A49 Lifecycle
 * 场景：定位要在页面显示时开，离开时关。以前每个页面的 onStart、onStop 都要写一遍，还老是忘。
 */
class A49_Lifecycles : CasePage() {
    /** 自己管自己：页面只要 addObserver 一次 */
    inner class Location : DefaultLifecycleObserver {
        override fun onStart(owner: LifecycleOwner) { good("    定位：打开（页面看得见了）") }
        override fun onStop(owner: LifecycleOwner) { bad("    定位：关闭（页面看不见了）") }
        override fun onDestroy(owner: LifecycleOwner) { log("    定位：清理") }
    }

    /** 假的页面，好让我们用按钮控制它的状态 */
    // 关键：它负责记住现在的状态，并挨个通知观察者
    class FakePage : LifecycleOwner { override val lifecycle = LifecycleRegistry(this) }

    override fun build() {
        var page = FakePage()
        val live = MutableLiveData<Int>()
        var number = 0
        val state = add(requireContext().label("", 15f, C.blue, true))
        fun show() { state.text = "假页面现在的状态：${page.lifecycle.currentState}" }
        fun attach() {
            // ① 登记一次，以后它自己管自己
            page.lifecycle.addObserver(Location())
            // ② 关键：页面看不见时不会收到，销毁时自动取消，所以不会泄漏
            live.observe(page) { good("    LiveData 收到 $it") }
            show()
        }
        attach()

        title("1. 改变页面的状态")
        fun event(name: String, event: Lifecycle.Event) = name to { if (page.lifecycle.currentState == Lifecycle.State.DESTROYED) bad("已经销毁了，点“换个新页面”") else { log("→ $name"); page.lifecycle.handleLifecycleEvent(event); show() } }
        // ③ 手动改变假页面的状态
        buttons(event("onStart", Lifecycle.Event.ON_START), event("onResume", Lifecycle.Event.ON_RESUME), event("onPause", Lifecycle.Event.ON_PAUSE), event("onStop", Lifecycle.Event.ON_STOP), event("onDestroy", Lifecycle.Event.ON_DESTROY),
            "换个新页面" to { log("→ 新的页面"); page = FakePage(); attach() })

        title("2. 同时给 LiveData 发数据")
        // ④ 连着发 3 个数
        buttons("发 3 个数" to { repeat(3) { live.value = ++number }; log("→ 发了 ${number - 2}、${number - 1}、$number，现在是 ${page.lifecycle.currentState}") },
            // ⑤ 后来才加入的，会补上前面错过的
            "页面显示后才加的观察者" to { log("→ 再加一个定位：它会补上前面错过的"); if (page.lifecycle.currentState != Lifecycle.State.DESTROYED) page.lifecycle.addObserver(Location()) })
        text("试试：先 onStart，发 3 个数，全收到；再 onStop，发 3 个数，一个都没有；再 onStart，只收到最后一个。\n\n真的页面里，是一个看不见的 ReportFragment（新系统用 ActivityLifecycleCallbacks）把生命周期转告给 LifecycleRegistry。")
    }
}
