//! Holding yapısı: kademeler, bağlılık ve görev dağılımının denetimi.
//! Kimin ne yapacağına yönetici modeli karar verir. Bu modül yalnızca silsileyi ve dosya sınırlarını korur.
use crate::{
    memory::Result,
    model::{Agent, AgentSettings, Level, Seat, Task},
    workspace::path_key,
};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Kadro büyüdükçe araya yönetim katı girer. Küçük ekipte CTO doğrudan çalışanları yönetir.
fn layers(count: usize) -> (usize, usize) {
    match count {
        0..=6 => (0, 0),
        7..=15 => (2, 0),
        _ => ((count / 12).clamp(2, 5), (count / 7).clamp(3, 9)),
    }
}

pub fn levels(team: &[AgentSettings]) -> Vec<Option<Level>> {
    let active: Vec<usize> = (0..team.len()).filter(|i| !team[*i].disabled).collect();
    let (directors, leads) = layers(active.len());
    let mut result = vec![None; team.len()];
    let cto = active
        .iter()
        .copied()
        .find(|i| team[*i].level == Level::Cto)
        .or_else(|| {
            active
                .iter()
                .copied()
                .find(|i| team[*i].level == Level::Auto)
        })
        .or_else(|| active.first().copied());
    let mut position = 0;
    for &i in &active {
        result[i] = Some(if Some(i) == cto {
            Level::Cto
        } else {
            let auto = if position < directors {
                Level::Director
            } else if position < directors + leads {
                Level::Lead
            } else {
                Level::Worker
            };
            position += 1;
            match team[i].level {
                Level::Auto => auto,
                Level::Cto => Level::Director,
                level => level,
            }
        });
    }
    // Yöneticiler kod yazmadığı için tek kişiden büyük her ekipte en az bir çalışan bulunur.
    if active.len() > 1
        && !result.contains(&Some(Level::Worker))
        && let Some(last) = active.iter().rev().find(|i| Some(**i) != cto)
    {
        result[*last] = Some(Level::Worker);
    }
    result
}

/// Yöneticinin önerdiği şemayı uygular. Silsileye uymayan bağları varsayılan yöneticiye bağlar.
pub fn resolve(team: &[AgentSettings], proposed: &[Seat]) -> Vec<Seat> {
    arrange(&levels(team), proposed)
}

/// CTO'nun istediği kadroyu kurar. Kimlikler kademe sırasına göre baştan numaralanır,
/// böylece şirket gereksiz boş koltuk taşımaz.
pub fn hire(boss: Agent, limit: usize, proposed: &mut Vec<Seat>, tasks: &mut [Task]) -> Result<()> {
    let mut seen = HashSet::from([boss]);
    let mut staff: Vec<Seat> = std::mem::take(proposed)
        .into_iter()
        .filter(|seat| seen.insert(seat.agent))
        .collect();
    for task in tasks.iter() {
        if seen.insert(task.owner) {
            staff.push(Seat {
                agent: task.owner,
                level: Level::Worker,
                title: task.title.clone(),
                ..Seat::default()
            });
        }
    }
    for seat in &mut staff {
        if seat.level < Level::Director {
            seat.level = Level::Worker;
        }
    }
    if !staff.iter().any(|seat| seat.level == Level::Worker) {
        return Err("Add at least one Worker to org. Managers do not write code".into());
    }
    if staff.len() + 1 > limit {
        return Err(format!("The team can have at most {limit} people including you").into());
    }
    staff.sort_by_key(|seat| (seat.level, seat.agent));
    let mut ids = HashMap::from([(boss, Agent::new(0))]);
    for (i, seat) in staff.iter().enumerate() {
        ids.insert(seat.agent, Agent::new(i + 1));
    }
    let mut levels = vec![Some(Level::Cto)];
    for seat in &mut staff {
        levels.push(Some(seat.level));
        seat.agent = ids[&seat.agent];
        seat.reports_to = seat.reports_to.and_then(|to| ids.get(&to).copied());
    }
    for task in tasks {
        task.owner = ids[&task.owner];
    }
    *proposed = arrange(&levels, &staff);
    Ok(())
}

fn arrange(levels: &[Option<Level>], proposed: &[Seat]) -> Vec<Seat> {
    let of = |level: Level| -> Vec<Agent> {
        Agent::roster(levels.len())
            .filter(|a| levels[a.index()] == Some(level))
            .collect()
    };
    let mut loads: HashMap<Agent, usize> = HashMap::new();
    let mut seats = Vec::new();
    for level in Level::CHAIN {
        for agent in of(level) {
            let plan = proposed.iter().find(|seat| seat.agent == agent);
            let reports_to = if level == Level::Cto {
                None
            } else {
                plan.and_then(|seat| seat.reports_to)
                    .filter(|boss| {
                        levels
                            .get(boss.index())
                            .copied()
                            .flatten()
                            .is_some_and(|other| other < level)
                    })
                    .or_else(|| {
                        Level::CHAIN
                            .into_iter()
                            .rev()
                            .filter(|other| *other < level)
                            .map(of)
                            .find(|bosses| !bosses.is_empty())
                            .and_then(|bosses| {
                                bosses
                                    .into_iter()
                                    .min_by_key(|boss| loads.get(boss).copied().unwrap_or(0))
                            })
                    })
            };
            if let Some(boss) = reports_to {
                *loads.entry(boss).or_default() += 1;
            }
            let text = |value: Option<&String>, fallback: &str| {
                value
                    .map(|v| v.trim().chars().take(60).collect::<String>())
                    .filter(|v| !v.is_empty())
                    .unwrap_or_else(|| fallback.to_owned())
            };
            seats.push(Seat {
                agent,
                level,
                title: text(plan.map(|p| &p.title), level.label()),
                department: text(plan.map(|p| &p.department), ""),
                reports_to,
            });
        }
    }
    seats
}

pub fn seat(org: &[Seat], agent: Agent) -> Option<&Seat> {
    org.iter().find(|seat| seat.agent == agent)
}

/// Altında çalışan bulunan yöneticiler ve doğrudan bağlı çalışanlar görev alabilir.
/// Tek kişilik kadroda CTO işi kendisine verir ve kendisi yapar.
pub fn reports(org: &[Seat], boss: Agent) -> Vec<Agent> {
    if org.len() == 1 {
        return vec![boss];
    }
    org.iter()
        .filter(|seat| seat.reports_to == Some(boss))
        .filter(|seat| seat.level == Level::Worker || !reports(org, seat.agent).is_empty())
        .map(|seat| seat.agent)
        .collect()
}

/// Yönetici kod yazmaz. Tek istisna kadroda başka kimsenin olmamasıdır.
pub fn writes_code(org: &[Seat], agent: Agent) -> bool {
    org.len() == 1 || seat(org, agent).is_some_and(|s| s.level == Level::Worker)
}

pub fn within(path: &str, scope: &[String]) -> bool {
    let path = path.to_lowercase();
    scope.iter().any(|entry| {
        let entry = entry.to_lowercase();
        entry == "/" || entry == path || entry.ends_with('/') && path.starts_with(&entry)
    })
}

/// Kademe atlayan görevi zincirdeki doğru kişiye verir. Kendine iş yazan yöneticinin görevi
/// en az yüklü ekip üyesine geçer.
fn settle_owner(org: &[Seat], boss: Agent, team: &[Agent], owner: Agent, tasks: &[Task]) -> Agent {
    let mut at = Some(owner);
    while let Some(agent) = at {
        if team.contains(&agent) {
            return agent;
        }
        at = seat(org, agent).and_then(|s| s.reports_to);
    }
    if owner != boss {
        return owner;
    }
    team.iter()
        .copied()
        .min_by_key(|agent| tasks.iter().filter(|t| t.owner == *agent).count())
        .unwrap_or(owner)
}

fn clean_paths(paths: &mut Vec<String>, files: &BTreeMap<String, u64>) {
    let mut seen = HashSet::new();
    for path in paths.iter_mut() {
        let mut value = path.trim().replace('\\', "/");
        while let Some(rest) = value.strip_prefix("./") {
            value = rest.to_owned();
        }
        for wildcard in ["/**/*", "/**", "/*"] {
            if let Some(rest) = value.strip_suffix(wildcard) {
                value = format!("{rest}/");
                break;
            }
        }
        if matches!(value.as_str(), "." | "*" | "**" | "") {
            value = "/".into();
        }
        let folder = format!("{}/", value.trim_end_matches('/'));
        if value != "/"
            && !value.ends_with('/')
            && !files.contains_key(&value)
            && files.keys().any(|file| file.starts_with(&folder))
        {
            value = folder;
        }
        // Yazım farkı aynı dosyayı ikinci bir dosya gibi göstermesin.
        if let Some(real) = files.keys().find(|file| file.eq_ignore_ascii_case(&value)) {
            value.clone_from(real);
        }
        *path = value;
    }
    paths.retain(|path| seen.insert(path.to_lowercase()));
}

/// Çalışana klasör yazıldıysa ve klasör küçükse içindeki dosyalar açıkça listelenir.
fn expand_folders(paths: &mut Vec<String>, files: &BTreeMap<String, u64>) {
    let mut result = Vec::new();
    for path in paths.drain(..) {
        let scope = [path.clone()];
        let inside: Vec<_> = files.keys().filter(|file| within(file, &scope)).collect();
        if path.ends_with('/') && (1..=8).contains(&inside.len()) {
            result.extend(inside.into_iter().cloned());
        } else {
            result.push(path);
        }
    }
    let mut seen = HashSet::new();
    result.retain(|path| seen.insert(path.to_lowercase()));
    *paths = result;
}

fn follows(tasks: &[Task], later: usize, earlier: usize) -> bool {
    let mut stack = vec![later];
    let mut seen = HashSet::new();
    while let Some(at) = stack.pop() {
        for dep in &tasks[at].depends_on {
            if let Some(next) = tasks.iter().position(|t| &t.id == dep) {
                if next == earlier {
                    return true;
                }
                if seen.insert(next) {
                    stack.push(next);
                }
            }
        }
    }
    false
}

/// Dosyaları bir modele sığmayan görevi dosya gruplarına böler. Parçalar farklı dosya yazdığı için
/// ekipteki boş çalışanlara dağılır ve birlikte ilerler. Tek başına büyük dosya bölünmez,
/// çalışan onu satır aralıklarıyla okur.
fn split_large(
    org: &[Seat],
    team: &[Agent],
    files: &BTreeMap<String, u64>,
    budget: u64,
    tasks: &mut Vec<Task>,
) {
    let cost = |path: &String| files.get(path).copied().unwrap_or(0).div_ceil(3);
    for i in 0..tasks.len() {
        let total: u64 = tasks[i].write.iter().map(cost).sum();
        if total <= budget || tasks[i].write.len() < 2 || !writes_code(org, tasks[i].owner) {
            continue;
        }
        let mut groups: Vec<(u64, Vec<String>)> = Vec::new();
        for path in std::mem::take(&mut tasks[i].write) {
            let size = cost(&path);
            match groups.iter_mut().find(|(used, _)| used + size <= budget) {
                Some((used, group)) => {
                    *used += size;
                    group.push(path);
                }
                None => groups.push((size, vec![path])),
            }
        }
        let count = groups.len();
        let whole = tasks[i].clone();
        let mut parts = Vec::new();
        for (n, (_, write)) in groups.into_iter().enumerate() {
            let mut part = whole.clone();
            part.brief = format!(
                "Part {} of {count}. The original task was too large for one model, so change only these files: {}. The other parts are handled separately.\n{}",
                n + 1,
                write.join(", "),
                whole.brief
            );
            part.write = write;
            if n == 0 {
                tasks[i] = part;
                continue;
            }
            part.id = format!("{}-{}", whole.id, n + 1);
            part.owner = team
                .iter()
                .copied()
                .filter(|agent| writes_code(org, *agent))
                .min_by_key(|agent| tasks.iter().filter(|t| t.owner == *agent).count())
                .unwrap_or(whole.owner);
            parts.push(part.id.clone());
            tasks.push(part);
        }
        // Bu işi bekleyenler bütün parçaları bekler.
        for task in tasks.iter_mut() {
            if task.depends_on.contains(&whole.id) {
                task.depends_on.extend(parts.iter().cloned());
            }
        }
    }
}

pub fn check_assignments(
    org: &[Seat],
    boss: Agent,
    scope: &[String],
    files: &BTreeMap<String, u64>,
    budget: u64,
    tasks: &mut Vec<Task>,
) -> Result<()> {
    let team = reports(org, boss);
    if tasks.is_empty() || tasks.len() > Agent::MAX * 2 {
        return Err("assignments needs at least one task and at most 128".into());
    }
    for i in 0..tasks.len() {
        tasks[i].owner = settle_owner(org, boss, &team, tasks[i].owner, tasks);
    }
    let mut ids = HashSet::new();
    for task in tasks.iter_mut() {
        clean_paths(&mut task.write, files);
        clean_paths(&mut task.read, files);
        let worker = writes_code(org, task.owner);
        if worker {
            expand_folders(&mut task.write, files);
        }
        task.read
            .retain(|path| files.contains_key(path) || !worker && path.ends_with('/'));
        if task.acceptance.is_empty() {
            task.acceptance.push(task.goal.clone());
        }
        if task.id.trim().is_empty() || !ids.insert(task.id.clone()) {
            return Err("Every task needs a unique id".into());
        }
        if task.goal.trim().is_empty() {
            return Err(format!("Task {} has an empty goal", task.id).into());
        }
        if !team.contains(&task.owner) {
            let allowed: Vec<String> = team.iter().map(|a| String::from(*a)).collect();
            return Err(format!(
                "The owner of task {} does not report to you directly. Valid owners: {}",
                task.id,
                allowed.join(", ")
            )
            .into());
        }
        for path in &task.write {
            if !within(path, scope) {
                return Err(format!("{path} is outside the write scope you were given").into());
            }
            if path.ends_with('/') {
                if worker {
                    return Err(format!(
                        "A worker task must list file names, not a folder: {path}"
                    )
                    .into());
                }
                if path != "/" {
                    path_key(path.trim_end_matches('/'))?;
                }
            } else {
                path_key(path)?;
            }
        }
        if task.read_only {
            task.write.clear();
        } else if task.write.is_empty() {
            return Err(format!(
                "Task {} has an empty write list. If code must change, add the files to write. If it is review only, set read_only=true",
                task.id
            )
            .into());
        }
        if worker && task.write.len() > 8 {
            return Err(format!("Split task {}. A task can write at most 8 files", task.id).into());
        }
    }
    for task in tasks.iter() {
        if let Some(missing) = task.depends_on.iter().find(|id| !ids.contains(*id)) {
            return Err(format!("Unknown dependency: {missing}").into());
        }
    }
    if let Some(task) = (0..tasks.len()).find(|i| follows(tasks, *i, *i)) {
        return Err(format!("Task {} has a circular dependency", tasks[task].id).into());
    }
    split_large(org, &team, files, budget, tasks);
    // Aynı yolu yazan işler asla birlikte çalışmaz. Yönetici sırayı yazmadıysa liste sırası geçerlidir.
    for a in 0..tasks.len() {
        for b in 0..a {
            let clash = tasks[a].write.iter().any(|p| within(p, &tasks[b].write))
                || tasks[b].write.iter().any(|p| within(p, &tasks[a].write));
            if clash && !follows(tasks, a, b) && !follows(tasks, b, a) {
                let earlier = tasks[b].id.clone();
                tasks[a].depends_on.push(earlier);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn team(count: usize) -> Vec<AgentSettings> {
        vec![AgentSettings::default(); count]
    }
    fn assignment(id: &str, owner: usize, write: &[&str], deps: &[&str]) -> Task {
        Task {
            id: id.into(),
            owner: Agent::new(owner),
            goal: "İş".into(),
            write: write.iter().map(|s| s.to_string()).collect(),
            depends_on: deps.iter().map(|s| s.to_string()).collect(),
            ..Task::default()
        }
    }

    #[test]
    fn every_team_size_has_one_cto_and_reachable_workers() {
        for count in 1..=Agent::MAX {
            let org = resolve(&team(count), &[]);
            assert_eq!(org.len(), count);
            assert_eq!(org.iter().filter(|s| s.level == Level::Cto).count(), 1);
            for seat in &org {
                match seat.reports_to {
                    None => assert_eq!(seat.level, Level::Cto),
                    Some(boss) => {
                        assert!(super::seat(&org, boss).is_some_and(|b| b.level < seat.level));
                    }
                }
                if seat.level != Level::Worker && count > 1 {
                    assert!(!reports(&org, seat.agent).is_empty(), "{count}");
                }
            }
        }
        let big = resolve(&team(60), &[]);
        for level in Level::CHAIN {
            assert!(big.iter().any(|s| s.level == level));
        }
    }

    #[test]
    fn manager_shapes_the_chart_but_cannot_break_the_chain() {
        let team = team(8);
        let mut plan = resolve(&team, &[]);
        let worker = Agent::new(7);
        for seat in &mut plan {
            if seat.agent == worker {
                seat.title = "Android geliştirici".into();
                seat.reports_to = Some(Agent::new(2));
            }
            if seat.agent == Agent::new(6) {
                seat.reports_to = Some(worker);
            }
        }
        let org = resolve(&team, &plan);
        let moved = seat(&org, worker).unwrap();
        assert_eq!(moved.title, "Android geliştirici");
        assert_eq!(moved.reports_to, Some(Agent::new(2)));
        assert_ne!(
            seat(&org, Agent::new(6)).unwrap().reports_to,
            Some(worker),
            "çalışan yönetici olamaz"
        );
    }

    #[test]
    fn cto_hires_only_the_people_the_job_needs() {
        let seat = |id: usize, level, boss: usize| Seat {
            agent: Agent::new(id),
            level,
            reports_to: Some(Agent::new(boss)),
            ..Seat::default()
        };
        let mut org = vec![
            seat(20, Level::Worker, 9),
            seat(9, Level::Director, 0),
            seat(21, Level::Worker, 9),
        ];
        let mut tasks = vec![assignment("1", 9, &["a/"], &[])];
        hire(Agent::new(0), 30, &mut org, &mut tasks).unwrap();
        assert_eq!(org.len(), 4);
        assert_eq!(tasks[0].owner, Agent::new(1));
        assert_eq!(reports(&org, Agent::new(1)).len(), 2);
        assert_eq!(reports(&org, Agent::new(0)), [Agent::new(1)]);
        // Şemada adı geçmeyen görev sahibi çalışan olarak işe alınır.
        let mut org = Vec::new();
        let mut tasks = vec![assignment("1", 7, &["a"], &[])];
        hire(Agent::new(0), 30, &mut org, &mut tasks).unwrap();
        assert_eq!((org.len(), tasks[0].owner), (2, Agent::new(1)));
        let mut only_boss = vec![seat(1, Level::Director, 0)];
        assert!(hire(Agent::new(0), 30, &mut only_boss, &mut []).is_err());
        let mut many = (1..9).map(|i| seat(i, Level::Worker, 0)).collect();
        assert!(hire(Agent::new(0), 5, &mut many, &mut []).is_err());
    }

    #[test]
    fn explicit_levels_and_disabled_seats_are_respected() {
        let mut team = team(4);
        team[3].level = Level::Cto;
        team[1].disabled = true;
        let levels = levels(&team);
        assert_eq!(levels[3], Some(Level::Cto));
        assert_eq!(levels[1], None);
        assert_eq!(levels[0], Some(Level::Worker));
    }

    #[test]
    fn assignments_stay_in_scope_and_never_collide() {
        let org = resolve(&team(4), &[]);
        let files = BTreeMap::from([("web/src/a.ts".into(), 1), ("web/src/b.ts".into(), 1)]);
        let scope = vec!["web/".to_owned()];
        let check = |mut tasks: Vec<Task>| {
            check_assignments(&org, Agent::new(0), &scope, &files, 100_000, &mut tasks)
                .map(|()| tasks)
        };
        assert!(
            check(vec![
                assignment("1", 1, &["web/src/a.ts"], &[]),
                assignment("2", 2, &["web/src/yeni.ts"], &[]),
            ])
            .is_ok()
        );
        let same = |deps: &[&str]| {
            check(vec![
                assignment("1", 1, &["web/src/a.ts"], &[]),
                assignment("2", 2, &[".\\web\\src\\A.ts"], deps),
            ])
        };
        assert_eq!(same(&[]).unwrap()[1].depends_on, ["1"]);
        assert_eq!(same(&["1"]).unwrap()[1].depends_on, ["1"]);
        assert!(check(vec![assignment("1", 1, &["server/x.rs"], &[])]).is_err());
        let small = check(vec![assignment("1", 1, &["web/src"], &[])]).unwrap();
        assert_eq!(small[0].write, ["web/src/a.ts", "web/src/b.ts"]);
        assert!(check(vec![assignment("1", 1, &["web/bos/"], &[])]).is_err());
        assert!(check(vec![assignment("1", 40, &["web/src/a.ts"], &[])]).is_err());
        // Yönetici işi kendine yazarsa görev ekibine iner, kod yazma yetkisi yükselmez.
        let moved = check(vec![assignment("1", 0, &["web/src/a.ts"], &[])]).unwrap();
        assert_ne!(moved[0].owner, Agent::new(0));
        assert!(check(vec![assignment("1", 1, &["web/../x"], &[])]).is_err());
        assert!(check(vec![assignment("1", 1, &["web/x"], &["1"])]).is_err());
        assert!(check(vec![assignment("1", 1, &[], &[])]).is_err());
        let mut review = assignment("1", 1, &[], &[]);
        review.read_only = true;
        assert!(check(vec![review]).is_ok());
    }

    #[test]
    fn work_larger_than_a_model_is_split_between_workers() {
        let org = resolve(&team(4), &[]);
        let files: BTreeMap<String, u64> =
            [("a", 90_000), ("b", 90_000), ("c", 90_000), ("d", 3_000)]
                .map(|(name, size)| (format!("{name}.json"), size))
                .into();
        let mut tasks = vec![
            assignment("1", 1, &["a.json", "b.json", "c.json", "d.json"], &[]),
            assignment("2", 2, &["yeni.ts"], &["1"]),
        ];
        let scope = ["/".to_owned()];
        check_assignments(&org, Agent::new(0), &scope, &files, 61_000, &mut tasks).unwrap();
        assert_eq!(tasks.len(), 3);
        assert_eq!(tasks[0].write, ["a.json", "b.json", "d.json"]);
        assert_eq!(tasks[2].write, ["c.json"]);
        assert_ne!(tasks[2].owner, tasks[0].owner);
        assert_eq!(tasks[1].depends_on, ["1", "1-2"]);
        let mut single = vec![assignment("1", 1, &["a.json"], &[])];
        check_assignments(&org, Agent::new(0), &scope, &files, 1_000, &mut single).unwrap();
        assert_eq!(single.len(), 1, "tek dosya satır satır okunur");
    }
}
