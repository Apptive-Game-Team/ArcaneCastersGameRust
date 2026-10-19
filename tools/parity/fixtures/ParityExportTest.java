package com.wordonline.server.game.preview;

import com.fasterxml.jackson.databind.ObjectMapper;
import com.wordonline.server.game.domain.Parameters;
import com.wordonline.server.game.domain.magic.Magic;
import com.wordonline.server.game.domain.parameter.*;
import com.wordonline.server.game.domain.object.prefab.*;
import com.wordonline.server.game.service.ParameterService;
import com.wordonline.server.preview.*;
import org.junit.jupiter.api.Test;
import org.springframework.context.annotation.ClassPathScanningCandidateComponentProvider;
import org.springframework.core.type.filter.AssignableTypeFilter;
import org.springframework.stereotype.Component;
import java.nio.file.*;
import java.util.*;
import static org.mockito.Mockito.*;

/** Throwaway parity export: the production recorder over the test fixture inputs. */
class ParityExportTest {
    @Test void export() throws Exception {
        Map<String, Double> inputs = new TreeMap<>();
        Map<String, Magic> magics = new TreeMap<>();
        Map<String, PrefabInitializer> prefabs = new HashMap<>();
        for (GameObjectKey owner : GameObjectKey.values()) for (ParameterKey parameter : ParameterKey.values()) {
            try { inputs.put(owner.dbName() + "." + parameter.dbName(), RemainingMagicPreviewTest.fixtureValue(owner.dbName(), parameter.dbName())); }
            catch (AssertionError ignored) { }
        }
        for (String owner : List.of("pve_nature_slime_nest", "pve_water_slime_nest"))
            for (ParameterKey parameter : ParameterKey.values()) {
                try { inputs.put(owner + "." + parameter.dbName(), RemainingMagicPreviewTest.fixtureValue(owner, parameter.dbName())); }
                catch (AssertionError ignored) { }
            }
        ParameterService service = mock(ParameterService.class);
        when(service.getValue(anyString(), anyString())).thenAnswer(call -> inputs.getOrDefault(call.getArgument(0) + "." + call.getArgument(1), 1d));
        when(service.getValueOrDefault(anyString(), anyString(), anyDouble())).thenAnswer(call ->
                inputs.getOrDefault(call.getArgument(0) + "." + call.getArgument(1), call.getArgument(2)));
        Parameters parameters = new Parameters(service);
        var scanner = new ClassPathScanningCandidateComponentProvider(false);
        scanner.addIncludeFilter(new AssignableTypeFilter(Magic.class));
        long id = 1;
        for (var bean : scanner.findCandidateComponents("com.wordonline.server.game.domain.magic.implement")) {
            Class<?> type = Class.forName(bean.getBeanClassName());
            var constructor = type.getConstructors()[0];
            Object[] args = Arrays.stream(constructor.getParameterTypes()).map(dependency -> {
                if (dependency == Parameters.class) return parameters;
                if (dependency == com.wordonline.server.game.domain.magic.implement.shoot.VineTossMagic.class)
                    return new com.wordonline.server.game.domain.magic.implement.shoot.VineTossMagic();
                throw new IllegalArgumentException(dependency.getSimpleName());
            }).toArray();
            Magic magic = (Magic)constructor.newInstance(args);
            magic.id = id++;
            magic.name = type.getAnnotation(Component.class).value();
            magics.put(magic.name, magic);
        }
        for (PrefabType type : PrefabType.values()) {
            try { prefabs.put(type.getBeanName(), RemainingMagicPreviewTest.initializer(type, parameters)); }
            catch (AssertionError ignored) { }
        }
        PreviewRecorder recorder = new PreviewRecorder(prefabs, new PreviewProperties(512, 600, 4 * 1024 * 1024));
        ObjectMapper json = new ObjectMapper();
        Path directory = Path.of(System.getProperty("parity.out", "build/parity/java"));
        Files.createDirectories(directory);
        Files.writeString(directory.resolve("_inputs.json"), json.writeValueAsString(inputs));
        List<String> failures = new ArrayList<>();
        for (String name : magics.keySet()) {
            try {
                Files.write(directory.resolve(name + ".json"), json.writeValueAsBytes(recorder.record(name, inputs, magics)));
            } catch (Exception e) { failures.add(name + ": " + e); }
        }
        Files.writeString(directory.resolve("_failures.txt"), String.join("\n", failures));
        Files.writeString(directory.resolve("_magics.txt"), String.join("\n", magics.keySet()));
    }
}
