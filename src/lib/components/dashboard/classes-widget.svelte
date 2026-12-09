<script lang="ts">
  import type { DashboardClass, GradingScheme } from "$lib/ipc";
  import { formatGrade, schemeForClass } from "$lib/dashboard-utils.js";
  import { classesState } from "$lib/classes-state.svelte.js";
  import { effectiveClassColor } from "$lib/class-colors";
  import ClassCard from "$lib/components/class-card.svelte";
  import DashboardWidget from "$lib/components/dashboard-widget.svelte";
  import UsersIcon from "@lucide/svelte/icons/users";

  /**
   * Widget „Klassen“ (span 2, NICHT self-hiding: der Empty-State „Klasse anlegen“
   * bleibt sichtbar). Klassenkarten inkl. „N offen“-Badges für unvollständige
   * Leistungen je Klasse.
   */
  let {
    classes,
    schemes,
    incompleteByClass,
    examClassIds,
    loading = false,
  }: {
    classes: DashboardClass[];
    schemes: GradingScheme[];
    /** Unvollständige (vergangene) Leistungen gruppiert nach Klassen-ID. */
    incompleteByClass: Map<number, number>;
    /** Klassen-IDs mit irgendeiner Leistung (anstehend oder unvollständig). */
    examClassIds: Set<number>;
    loading?: boolean;
  } = $props();
</script>

<DashboardWidget title="Klassen" icon={UsersIcon} count={classes.length} span={2} {loading}>
  <div class="grid grid-cols-2 gap-3 p-3 sm:grid-cols-3">
    {#each classes as cls (cls.class_id)}
      {@const subject = classesState.subjectById(cls.subject_id)}
      {@const scheme = schemeForClass(schemes, classes, cls.class_id)}
      <ClassCard
        name={cls.name}
        href={`/classes/${cls.class_id}`}
        studentCount={cls.student_count}
        averageText={formatGrade(cls.class_average, scheme)}
        color={effectiveClassColor(cls.color, subject?.color ?? "#6b7280")}
        subjectName={subject?.name}
        incompleteCount={incompleteByClass.get(cls.class_id) ?? 0}
        hint={cls.student_count === 0
          ? { label: "Schüler anlegen", href: `/classes/${cls.class_id}` }
          : !examClassIds.has(cls.class_id)
            ? { label: "Erste Leistung anlegen", href: "/assessments?create=1" }
            : undefined}
      />
    {/each}
  </div>
</DashboardWidget>
