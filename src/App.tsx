import { useEffect } from "react";
import { HashRouter, Navigate, NavLink, Route, Routes, useLocation } from "react-router-dom";
import {
  CalendarCheck,
  ClipboardCheck,
  CalendarRange,
  History,
  Layers,
  ListTodo,
  BookOpen,
  NotebookPen,
  Sprout,
  Target,
  Search,
  Settings,
} from "lucide-react";
import TodayPage from "./pages/TodayPage";
import PlansPage from "./pages/PlansPage";
import PlanImportPage from "./pages/PlanImportPage";
import ReviewPage from "./pages/ReviewPage";
import DiaryPage from "./pages/DiaryPage";
import NotesPage from "./pages/NotesPage";
import WeeklyPage from "./pages/WeeklyPage";
import RetroPage from "./pages/RetroPage";
import HistoryPage from "./pages/HistoryPage";
import GoalsPage from "./pages/GoalsPage";
import SkillsPage from "./pages/SkillsPage";
import SettingsPage from "./pages/SettingsPage";
import { ReminderBanner } from "./components/reminders/ReminderBanner";
import { SearchOverlay } from "./components/search/SearchOverlay";
import { useThemeStore } from "./theme/useTheme";

/** 每个模块一个色相：导航选中、页标题短线、首块指标都取用 --chapter。 */
const NAV = [
  { to: "/", label: "今日", icon: CalendarCheck, chapter: "today" },
  { to: "/plans", label: "计划", icon: ListTodo, chapter: "plan" },
  { to: "/review", label: "复习", icon: Layers, chapter: "review" },
  { to: "/diary", label: "日记", icon: NotebookPen, chapter: "diary" },
  { to: "/notes", label: "笔记", icon: BookOpen, chapter: "note" },
  { to: "/weekly", label: "周报", icon: CalendarRange, chapter: "weekly" },
  { to: "/retro", label: "复盘", icon: ClipboardCheck, chapter: "weekly" },
  { to: "/history", label: "历史", icon: History, chapter: "history" },
  { to: "/goals", label: "目标", icon: Target, chapter: "path" },
  { to: "/skills", label: "技能", icon: Sprout, chapter: "skill" },
  { to: "/settings", label: "设置", icon: Settings, chapter: "settings" },
];

/** 子路由跟随父模块的色相。 */
function chapterOf(pathname: string): string {
  if (pathname.startsWith("/plans")) return "plan";
  const hit = NAV.find((n) => n.to !== "/" && pathname.startsWith(n.to));
  return hit?.chapter ?? "today";
}

function Shell() {
  const { pathname } = useLocation();
  const chapter = chapterOf(pathname);

  return (
    <div className="app-shell" data-chapter={chapter}>
      <aside className="app-nav">
        <div className="app-brand">
          <h1 className="riso-title">拾级</h1>
        </div>
        <nav aria-label="主导航">
          {NAV.map(({ to, label, icon: Icon, chapter: navChapter }) => (
            <NavLink
              key={to}
              to={to}
              end={to === "/"}
              data-chapter={navChapter}
              className={({ isActive }) =>
                isActive ? "nav-link nav-link-active" : "nav-link"
              }
            >
              <Icon size={18} strokeWidth={2} aria-hidden />
              <span>{label}</span>
            </NavLink>
          ))}
        </nav>
        {/* 搜索是全局的，所以不归任何模块；放在导航底部，不挤动既有的行位置 */}
        <button
          type="button"
          className="nav-search"
          onClick={() => window.dispatchEvent(new Event("shiji:open-search"))}
          aria-label="搜索全部内容"
        >
          <Search size={16} aria-hidden />
          <span>搜索</span>
          <kbd>⌘K</kbd>
        </button>
      </aside>
      <main className="app-main">
        <SearchOverlay />
        <ReminderBanner />
        <Routes>
          <Route path="/" element={<TodayPage />} />
          <Route path="/plans" element={<PlansPage />} />
          <Route path="/timer" element={<Navigate to="/plans" replace />} />
          <Route path="/plans/import" element={<PlanImportPage />} />
          <Route path="/review" element={<ReviewPage />} />
          <Route path="/diary" element={<DiaryPage />} />
          <Route path="/notes" element={<NotesPage />} />
          <Route path="/weekly" element={<WeeklyPage />} />
          <Route path="/retro" element={<RetroPage />} />
          <Route path="/history" element={<HistoryPage />} />
          <Route path="/goals" element={<GoalsPage />} />
          {/* 旧链接不失效：0.10.0 把「路径」升级成了「目标」 */}
          <Route path="/paths" element={<Navigate to="/goals" replace />} />
          <Route path="/skills" element={<SkillsPage />} />
          <Route path="/settings" element={<SettingsPage />} />
        </Routes>
      </main>
    </div>
  );
}

export default function App() {
  useEffect(() => {
    useThemeStore.getState().init();
  }, []);

  return (
    <HashRouter>
      <Shell />
    </HashRouter>
  );
}
