/** 雷达图无数据时的空态：不画空坐标轴。 */
export function ChartEmptyState() {
  return (
    <div
      className="card"
      style={{ textAlign: "center", padding: "var(--space-7)" }}
      role="status"
    >
      <h3>暂无雷达数据</h3>
      <p className="muted" style={{ marginTop: "var(--space-2)" }}>
        为技能填写分组后，雷达图会按分组展示等级均值
      </p>
    </div>
  );
}
