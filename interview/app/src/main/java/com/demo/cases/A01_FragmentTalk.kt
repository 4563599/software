package com.demo.cases

import android.graphics.Color
import android.os.Bundle
import android.view.LayoutInflater
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.os.bundleOf
import androidx.fragment.app.Fragment
import androidx.fragment.app.setFragmentResult
import androidx.fragment.app.viewModels
import androidx.lifecycle.MutableLiveData
import androidx.lifecycle.ViewModel
import com.demo.*

/**
 * A01 Activity 与 Fragment 通信
 * 场景：左边是充电桩列表，右边是详情。两个 Fragment 互不认识，点左边，右边要变。
 */
class A01_FragmentTalk : CasePage(), OnPick {

    /** 办法 1：大家共用一个 ViewModel */
    class Shared : ViewModel() { val picked = MutableLiveData<String>() }


    class ListFragment : Fragment() {
        // 关键：用父级的，两个 Fragment 拿到的才是同一个
        private val shared: Shared by viewModels({ requireParentFragment() })
        override fun onCreateView(inflater: LayoutInflater, box: ViewGroup?, state: Bundle?) = LinearLayout(requireContext()).apply {
            orientation = LinearLayout.VERTICAL
            fun row(text: String, action: () -> Unit) = addView(context.button(text) { action() }, LinearLayout.LayoutParams(MATCH, WRAP).apply { bottomMargin = 6.dp })
            // ① 点“ViewModel 发‘甲桩’”：改共用的数据
            row("ViewModel 发“甲桩”") { shared.picked.value = "甲桩" }
            // ② 点“Result 发‘乙桩’”：不用认识对方，按名字送
            row("Result 发“乙桩”") { setFragmentResult("pick", bundleOf("name" to "乙桩")) }
            // ③ 点“接口 发‘丙桩’”：告诉父级，由它转告
            row("接口 发“丙桩”") { (parentFragment as OnPick).onPick("丙桩") }
        }
    }

    class DetailFragment : Fragment() {
        private val shared: Shared by viewModels({ requireParentFragment() })
        private lateinit var view: TextView
        override fun onCreateView(inflater: LayoutInflater, box: ViewGroup?, state: Bundle?) = requireContext().label("", 15f, Color.WHITE, true).apply {
            background = round(C.green)
            setPadding(10.dp, 10.dp, 10.dp, 10.dp)
            view = this
            // ④ 刚打开时：用 arguments 带进来
            show(arguments?.getString("first") ?: "")
            // 关键：用 viewLifecycleOwner，页面不在了自动不收
            // ① 送到这里
            shared.picked.observe(viewLifecycleOwner) { show("$it\n（ViewModel 送来的）") }
            // ② 送到这里
            parentFragmentManager.setFragmentResultListener("pick", viewLifecycleOwner) { _, bundle -> show("${bundle.getString("name")}\n（Result 送来的）") }
        }
        fun show(text: String) { view.text = "详情\n\n$text" }
    }

    override fun build() {
        val left = FrameLayout(requireContext()).apply { id = 1001 }
        val right = FrameLayout(requireContext()).apply { id = 1002 }
        compare("列表 Fragment", left, "详情 Fragment", right, 170, judge = false)
        childFragmentManager.beginTransaction()
            .replace(1001, ListFragment())
            .replace(1002, DetailFragment().apply { arguments = bundleOf("first" to "刚打开\n（arguments 带来的）") }).commit()

        text("不要这样写：new DetailFragment(\"甲桩\")。横竖屏切换后，系统用没有参数的构造方法重新创建它，数据就丢了，还可能崩溃。")
        log("点左边的按钮，看右边")
    }

    // 接口的办法：中间人转一手
    override fun onPick(name: String) {
        // ③ 送到这里，再转给右边
        log("父级收到接口回调：$name，再转给详情")
        (childFragmentManager.findFragmentById(1002) as DetailFragment).show("$name\n（接口回调送来的）")
    }
}

/** 办法 3：Fragment 只认识这个接口，由装它的那一方实现 */
interface OnPick { fun onPick(name: String) }
