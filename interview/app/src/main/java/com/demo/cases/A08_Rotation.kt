package com.demo.cases

import android.content.pm.ActivityInfo
import android.os.Bundle
import androidx.fragment.app.viewModels
import androidx.lifecycle.ViewModel
import com.demo.*

/**
 * A08 横竖屏切换、ViewModel
 * 场景：数了几下，手机一横过来，数字没了。
 */
class A08_Rotation : CasePage() {
    class Counter : ViewModel() {
        var count = 0
        override fun onCleared() { Events.send("life", "ViewModel.onCleared（页面真的关了，才会走到这里）") }
    }

    private var plain = 0                                   // 普通变量：页面重建就没了
    private var saved = 0                                   // 存进 Bundle：重建、甚至进程被杀都还在，但只能存小东西
    private val model: Counter by viewModels()              // 关键：重建后拿到的还是原来那个对象

    /** 转屏经过了哪些方法。页面会重建，所以记在页面外面 */
    companion object {
        private val history = ArrayList<String>()
        init { Events.listen("life") { if (!it.startsWith("Main")) history += it } }
    }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        saved = state?.getInt("saved") ?: 0                 // 关键：恢复
    }

    override fun onSaveInstanceState(out: Bundle) {
        super.onSaveInstanceState(out)
        out.putInt("saved", saved)                          // 关键：保存
    }

    override fun build() {
        val bars = Bars(requireContext())
        fun show() {
            bars.put("普通变量", plain.toDouble(), "$plain", C.red)
            bars.put("onSaveInstanceState", saved.toDouble(), "$saved", C.orange)
            bars.put("ViewModel", model.count.toDouble(), "${model.count}", C.green)
        }
        val activity = requireActivity()
        buttons("加一" to { plain++; saved++; model.count++; show() },
            "横竖屏切换" to {
                history.clear(); history += "—— 切换一次，经过了这些 ——"
                val wide = resources.displayMetrics.widthPixels > resources.displayMetrics.heightPixels
                activity.requestedOrientation = if (wide) ActivityInfo.SCREEN_ORIENTATION_PORTRAIT else ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE
            },
            "只重建页面" to { history.clear(); history += "—— 重建一次，经过了这些 ——"; activity.recreate() })
        add(bars, top = 14)
        text("先点几下“加一”，再切换，看谁还在。ViewModel 对象编号：${System.identityHashCode(model)}，切换前后不变。")
        main.postDelayed({ if (history.size > 1 && history[0].startsWith("—")) history.forEach { log(it) } }, 400)
        show()
    }
}
