package com.demo.cases

import android.graphics.Color
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.TextView
import androidx.fragment.app.viewModels
import androidx.lifecycle.LiveData
import androidx.lifecycle.MutableLiveData
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.demo.*
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * A54 MVC、MVP、MVVM
 * 场景：同一个登录页，写三遍。看代码放在哪、谁认识谁、页面关了会怎样。
 */
class A54_Mvx : CasePage() {
    /** 数据层：三种写法共用 */
    object Repository { fun login(name: String, done: (String?) -> Unit) { android.os.Handler(android.os.Looper.getMainLooper()).postDelayed({ done(if (name.isBlank()) null else "你好，$name") }, 1500) } }

    // ---------- MVC：页面什么都管 ----------
    inner class Mvc(private val form: Form) {
        fun login() { form.busy(); Repository.login(form.name()) { result -> form.show(result ?: "名字不能为空"); log("MVC：页面自己请求、自己判断、自己显示。几百行都堆在一起") } }
    }

    // ---------- MVP：页面只负责显示，Presenter 负责做事，中间靠接口 ----------
    interface LoginView { fun busy(); fun show(text: String) }
    class LoginPresenter(private val login: (String, (String?) -> Unit) -> Unit) {
        private var view: LoginView? = null
        fun attach(view: LoginView) { this.view = view }
        // 关键：页面关了要断开，不然请求没回来之前，它一直拿着页面
        fun detach() { view = null }
        // 只认识接口，所以可以不开手机就测试（见案例 U01）
        fun login(name: String) { view?.busy(); login(name) { result -> view?.show(result ?: "名字不能为空") } }
    }

    // ---------- MVVM：ViewModel 不认识页面，只管改数据；页面自己盯着数据 ----------
    class LoginModel : ViewModel() {
        private val _state = MutableLiveData("还没登录")
        val state: LiveData<String> = _state
        fun login(name: String) { viewModelScope.launch { _state.value = "登录中…"; delay(1500); _state.value = if (name.isBlank()) "名字不能为空" else "你好，$name" } }
    }
    private val model: LoginModel by viewModels()

    class Form(context: android.content.Context, title: String, color: Int, action: (Form) -> Unit) : LinearLayout(context), LoginView {
        private val input = EditText(context).apply { hint = "名字"; setText("小明"); textSize = 14f }
        private val result: TextView = context.label("还没登录", 13f, C.soft)
        init {
            orientation = VERTICAL; background = round(Color.WHITE, 8, C.line); setPadding(12.dp, 8.dp, 12.dp, 10.dp)
            addView(context.label(title, 14f, color, true))
            addView(LinearLayout(context).apply { gravity = 16; addView(input, LayoutParams(0, WRAP, 1f)); addView(context.button("登录", color) { action(this@Form) }) })
            addView(result)
        }
        fun name() = input.text.toString()
        override fun busy() { result.text = "登录中…" }
        override fun show(text: String) { result.text = text }
    }

    override fun build() {
        // ① MVC：页面自己请求、自己判断、自己显示
        val mvc = add(Form(requireContext(), "MVC", C.red) { Mvc(it).login() })
        val presenter = LoginPresenter(Repository::login)
        // ② MVP：页面交给 Presenter，它再叫页面显示
        val mvp = Form(requireContext(), "MVP", C.orange) { presenter.login(it.name()); log("MVP：页面 → Presenter → 页面.show()，互相认识，但隔着接口") }
        // ③ 打开时接上，关闭时断开
        presenter.attach(mvp); onClose { presenter.detach() }
        add(mvp)
        // ④ MVVM：页面只说“要登录”，不等它回答
        val mvvm = Form(requireContext(), "MVVM", C.green) { model.login(it.name()); log("MVVM：页面 → ViewModel 改数据 → 页面自己看到变化") }
        // ⑤ 关键：数据一变，界面自己跟着变
        model.state.observe(viewLifecycleOwner) { mvvm.show(it) }
        add(mvvm)
        buttons("三个都登录，马上转屏" to {
            // ⑥ 三个都发出请求，马上让页面重建
            Mvc(mvc).login(); presenter.login("小明"); model.login("小明")
            requireActivity().recreate()
        })
        text("登录要 1.5 秒。点上面的按钮：页面重建之后，只有 MVVM 还能显示结果，因为 ViewModel 没有被销毁；MVC 和 MVP 的结果都丢了。\n\n怎么选：很小的页面 MVC 就行；新项目用 MVVM。")
    }
}
